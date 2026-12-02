//! The few things Kitbag fetches from the internet (public IP lookup, update information) go
//! through here, so proxies, TLS-inspecting firewalls and policy are handled in one place.
//!
//! * Certificates: the Windows certificate store is used (rustls-native-certs), so a company
//!   proxy that re-signs traffic with its own root certificate works.
//! * Proxy, first match wins: policy, the user's own setting, `HTTPS_PROXY`/`HTTP_PROXY`, then
//!   the Windows (Internet Options) proxy. `NO_PROXY` and the Windows bypass list are honoured.
//! * Not supported directly: PAC/WPAD scripts, and proxies that need NTLM/Kerberos sign-in. On
//!   Windows a failed request is retried once through PowerShell, which uses the signed-in
//!   user's credentials for the proxy.
//! * Passwords inside a proxy address are never shown or logged.

use crate::platform::{self, Hive, RegValue};
use crate::policy;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProxyInfo {
    /// The proxy to use, or `None` for a direct connection.
    pub url: Option<String>,
    /// Where it was configured.
    pub source: String,
    /// Bypass list in effect (comma or semicolon separated).
    pub bypass: String,
    /// Something the user should know, e.g. a PAC script Kitbag cannot run.
    pub note: Option<String>,
}

/// `http://user:secret@host:3128` -> `http://user:***@host:3128`
pub fn redact_proxy(url: &str) -> String {
    match (url.find("://"), url.rfind('@')) {
        (Some(i), Some(at)) if at > i + 3 => {
            let creds = &url[i + 3..at];
            match creds.split_once(':') {
                Some((user, _)) => format!("{}{}:***{}", &url[..i + 3], user, &url[at..]),
                None => url.to_string(),
            }
        }
        _ => url.to_string(),
    }
}

fn with_scheme(s: &str) -> String {
    let s = s.trim();
    if s.contains("://") {
        s.to_string()
    } else {
        format!("http://{s}")
    }
}

/// The Windows proxy string is either `host:port` or `http=h:p;https=h:p;ftp=...`.
pub fn parse_system_proxy(server: &str) -> Option<String> {
    let server = server.trim();
    if server.is_empty() {
        return None;
    }
    if !server.contains('=') {
        return Some(with_scheme(server));
    }
    let find = |scheme: &str| {
        server.split(';').find_map(|part| {
            let (k, v) = part.split_once('=')?;
            (k.trim().eq_ignore_ascii_case(scheme) && !v.trim().is_empty()).then(|| with_scheme(v))
        })
    };
    find("https").or_else(|| find("http"))
}

/// Does `host` match a bypass list (`*.corp.example;10.*;<local>`)?
pub fn bypassed(host: &str, list: &str) -> bool {
    let host = host.to_lowercase();
    list.split(|c| c == ',' || c == ';').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).any(|p| {
        if p == "<local>" {
            return !host.contains('.');
        }
        if p == "*" {
            return true;
        }
        let p = p.trim_start_matches('.');
        if let Some(suffix) = p.strip_prefix("*.") {
            return host == suffix || host.ends_with(&format!(".{suffix}"));
        }
        if let Some(prefix) = p.strip_suffix('*') {
            return host.starts_with(prefix);
        }
        host == p || host.ends_with(&format!(".{p}"))
    })
}

/// Pure version of the lookup, so it can be tested: `env` reads an environment variable and
/// `reg` reads the Windows Internet Options.
pub fn resolve_with(
    policy_url: Option<String>,
    user_url: Option<String>,
    env: &dyn Fn(&str) -> Option<String>,
    reg: &dyn Fn(&str) -> Option<RegValue>,
) -> ProxyInfo {
    let env_bypass = env("NO_PROXY").or_else(|| env("no_proxy")).unwrap_or_default();
    if let Some(u) = policy_url {
        return ProxyInfo { url: Some(with_scheme(&u)), source: "organisation policy".into(), bypass: env_bypass, note: None };
    }
    if let Some(u) = user_url.filter(|u| !u.trim().is_empty()) {
        return ProxyInfo { url: Some(with_scheme(&u)), source: "Kitbag settings".into(), bypass: env_bypass, note: None };
    }
    for var in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"] {
        if let Some(v) = env(var).filter(|v| !v.trim().is_empty()) {
            return ProxyInfo { url: Some(with_scheme(&v)), source: format!("environment variable {var}"), bypass: env_bypass, note: None };
        }
    }
    let enabled = matches!(reg("ProxyEnable"), Some(RegValue::Dword(1)));
    let server = match reg("ProxyServer") {
        Some(RegValue::Text(t)) => Some(t),
        _ => None,
    };
    let overrides = match reg("ProxyOverride") {
        Some(RegValue::Text(t)) => t,
        _ => String::new(),
    };
    if enabled {
        if let Some(url) = server.as_deref().and_then(parse_system_proxy) {
            return ProxyInfo { url: Some(url), source: "Windows proxy settings".into(), bypass: overrides, note: None };
        }
    }
    let pac = matches!(reg("AutoConfigURL"), Some(RegValue::Text(ref t)) if !t.trim().is_empty());
    let auto = matches!(reg("AutoDetect"), Some(RegValue::Dword(1)));
    let note = if pac {
        Some("Windows uses a proxy script (PAC). Kitbag cannot run it directly, so it tries a direct connection first and then asks Windows (PowerShell). Set a proxy address in policy or settings if this fails.".to_string())
    } else if auto {
        Some("Windows detects the proxy automatically (WPAD). Kitbag cannot do that itself; it falls back to asking Windows (PowerShell) if a direct connection fails.".to_string())
    } else {
        None
    };
    ProxyInfo { url: None, source: "direct connection".into(), bypass: overrides, note }
}

pub fn resolve_proxy() -> ProxyInfo {
    let settings = crate::settings::Settings::load();
    resolve_with(
        policy::current().text(policy::PROXY_URL),
        settings.proxy,
        &|k| std::env::var(k).ok(),
        &|name| platform::reg_value(Hive::CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Internet Settings", name),
    )
}

fn host_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    authority.split(':').next().unwrap_or("").to_string()
}

/// An HTTP client for `target`, with the proxy that applies to that address.
pub fn agent_for(target: &str, timeout: Duration) -> Result<ureq::Agent, String> {
    let info = resolve_proxy();
    let mut b = ureq::AgentBuilder::new().timeout(timeout).user_agent(concat!("kitbag/", env!("CARGO_PKG_VERSION")));
    if let Some(p) = &info.url {
        if !bypassed(&host_of(target), &info.bypass) {
            let proxy = ureq::Proxy::new(p).map_err(|_| format!("the proxy address ({}) is not valid", redact_proxy(p)))?;
            b = b.proxy(proxy);
        }
    }
    Ok(b.build())
}

/// Plain-language reason for a failed request.
pub fn explain(e: &ureq::Error, via_proxy: bool) -> String {
    match e {
        ureq::Error::Status(407, _) => "the proxy wants a sign-in (407). Put credentials in the proxy address, or set the proxy in policy.".into(),
        ureq::Error::Status(code, _) => format!("the server answered HTTP {code}"),
        ureq::Error::Transport(t) => {
            let text = t.to_string();
            let lower = text.to_lowercase();
            if lower.contains("certificate") || lower.contains("unknownissuer") || lower.contains("invalid peer") {
                format!("the certificate was not trusted ({text}). A firewall that inspects HTTPS needs its root certificate in the Windows certificate store.")
            } else if via_proxy {
                format!("could not connect through the proxy ({text})")
            } else {
                format!("could not connect ({text})")
            }
        }
    }
}

#[cfg(windows)]
fn powershell_fetch(url: &str) -> Result<String, String> {
    let safe = url.replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; try {{ [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; \
         $p=[Net.WebRequest]::GetSystemWebProxy(); $p.Credentials=[Net.CredentialCache]::DefaultCredentials; [Net.WebRequest]::DefaultWebProxy=$p; \
         $r=Invoke-WebRequest -UseBasicParsing -Uri '{safe}' -TimeoutSec 20 -UseDefaultCredentials; \
         'KB_OK'; if ($r.Content -is [byte[]]) {{ [Text.Encoding]::UTF8.GetString($r.Content) }} else {{ $r.Content }} }} catch {{ 'KB_ERR ' + $_.Exception.Message }}"
    );
    let out = platform::powershell(&script)?;
    let out = out.trim_start_matches('\u{feff}').trim();
    match out.strip_prefix("KB_OK") {
        Some(body) => Ok(body.trim_start_matches(['\r', '\n']).to_string()),
        None => Err(out.trim_start_matches("KB_ERR ").lines().next().unwrap_or("unknown error").to_string()),
    }
}

/// Fetch a web page as text, honouring policy and the proxy rules above.
pub fn get_text(url: &str, timeout: Duration) -> Result<String, String> {
    if policy::current().network_lookups_disabled() {
        return Err("Blocked: internet lookups are turned off by your organisation.".into());
    }
    let info = resolve_proxy();
    let via_proxy = info.url.is_some() && !bypassed(&host_of(url), &info.bypass);
    let agent = agent_for(url, timeout)?;
    let first = agent
        .get(url)
        .set("Accept", "application/json, text/plain, */*")
        .call()
        .map_err(|e| explain(&e, via_proxy))
        .and_then(|r| r.into_string().map_err(|e| format!("could not read the answer: {e}")));
    match first {
        Ok(t) => Ok(t),
        #[cfg(windows)]
        Err(first_err) => powershell_fetch(url).map_err(|second| format!("{first_err}. Asking Windows instead also failed: {second}")),
        #[cfg(not(windows))]
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }
    fn no_reg(_: &str) -> Option<RegValue> {
        None
    }

    #[test]
    fn passwords_are_hidden() {
        assert_eq!(redact_proxy("http://bob:hunter2@proxy:3128"), "http://bob:***@proxy:3128");
        assert_eq!(redact_proxy("http://proxy:3128"), "http://proxy:3128");
        assert_eq!(redact_proxy("http://bob@proxy:3128"), "http://bob@proxy:3128");
        assert!(!redact_proxy("socks5://u:p%40ss@h:1080").contains("p%40ss"));
    }

    #[test]
    fn windows_proxy_strings() {
        assert_eq!(parse_system_proxy("proxy.corp:8080").as_deref(), Some("http://proxy.corp:8080"));
        assert_eq!(parse_system_proxy("http=a:80;https=b:443;ftp=c:21").as_deref(), Some("http://b:443"));
        assert_eq!(parse_system_proxy("http=a:80").as_deref(), Some("http://a:80"));
        assert_eq!(parse_system_proxy("ftp=c:21"), None);
        assert_eq!(parse_system_proxy("  "), None);
    }

    #[test]
    fn bypass_lists() {
        assert!(bypassed("intranet", "<local>"));
        assert!(!bypassed("ipinfo.io", "<local>"));
        assert!(bypassed("app.corp.example", "*.corp.example;10.*"));
        assert!(bypassed("corp.example", "*.corp.example"));
        assert!(bypassed("10.1.2.3", "localhost;10.*"));
        assert!(bypassed("api.example.com", "example.com"));
        assert!(!bypassed("notexample.com", "example.com"));
        assert!(!bypassed("x.y", ""));
        assert!(bypassed("anything.io", "*"));
    }

    #[test]
    fn precedence_policy_then_user_then_env_then_windows() {
        let reg = |k: &str| match k {
            "ProxyEnable" => Some(RegValue::Dword(1)),
            "ProxyServer" => Some(RegValue::Text("win:8080".into())),
            "ProxyOverride" => Some(RegValue::Text("<local>".into())),
            _ => None,
        };
        let env = |k: &str| (k == "HTTPS_PROXY").then(|| "http://env:1".to_string());
        let p = resolve_with(Some("pol:3128".into()), Some("usr:1".into()), &env, &reg);
        assert_eq!(p.url.as_deref(), Some("http://pol:3128"));
        assert_eq!(p.source, "organisation policy");
        let p = resolve_with(None, Some("usr:1".into()), &env, &reg);
        assert_eq!(p.source, "Kitbag settings");
        let p = resolve_with(None, None, &env, &reg);
        assert_eq!(p.url.as_deref(), Some("http://env:1"));
        let p = resolve_with(None, None, &no_env, &reg);
        assert_eq!(p.url.as_deref(), Some("http://win:8080"));
        assert_eq!(p.bypass, "<local>");
        let p = resolve_with(None, None, &no_env, &no_reg);
        assert_eq!(p.url, None);
        assert_eq!(p.source, "direct connection");
    }

    #[test]
    fn pac_and_wpad_are_explained_not_ignored() {
        let pac = |k: &str| (k == "AutoConfigURL").then(|| RegValue::Text("http://wpad/wpad.dat".into()));
        let p = resolve_with(None, None, &no_env, &pac);
        assert!(p.url.is_none() && p.note.unwrap().contains("PAC"));
        let wpad = |k: &str| (k == "AutoDetect").then(|| RegValue::Dword(1));
        assert!(resolve_with(None, None, &no_env, &wpad).note.unwrap().contains("WPAD"));
        assert!(resolve_with(None, None, &no_env, &no_reg).note.is_none());
    }

    #[test]
    fn host_extraction() {
        assert_eq!(host_of("https://ipinfo.io/json"), "ipinfo.io");
        assert_eq!(host_of("http://u:p@proxy.corp:8080/x"), "proxy.corp");
        assert_eq!(host_of("https://github.com:443/a"), "github.com");
    }

    #[test]
    fn invalid_proxy_gives_a_clear_error_without_the_password() {
        let r = ureq::Proxy::new("http://u:pw@");
        if r.is_err() {
            // the message we build never includes the password
            assert!(!redact_proxy("http://u:pw@").contains("pw"));
        }
    }
}
