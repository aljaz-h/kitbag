//! Public IP address and ISP, looked up on request from ipinfo.io (needs internet).
//! This is the only Kitbag tool that sends anything to a third party: your public IP
//! address reaches ipinfo.io as part of the request, as with any website.

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct PublicIp {
    pub ip: String,
    pub isp: String,
    pub asn: String,
    pub city: String,
    pub region: String,
    pub country: String,
    pub timezone: String,
    pub hostname: String,
}

pub fn parse_ipinfo(json: &str) -> Result<PublicIp, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "unexpected answer from the lookup service".to_string())?;
    if let Some(e) = v.get("error") {
        return Err(format!("lookup service error: {e}"));
    }
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let ip = s("ip");
    if ip.is_empty() {
        return Err("the lookup service did not return an address".into());
    }
    // "org" looks like "AS15169 Google LLC".
    let org = s("org");
    let (asn, isp) = match org.split_once(' ') {
        Some((a, name)) if a.starts_with("AS") => (a.to_string(), name.to_string()),
        _ => (String::new(), org),
    };
    Ok(PublicIp { ip, isp, asn, city: s("city"), region: s("region"), country: s("country"), timezone: s("timezone"), hostname: s("hostname") })
}

pub fn lookup() -> Result<PublicIp, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(8)).build();
    let body = agent
        .get("https://ipinfo.io/json")
        .set("Accept", "application/json")
        .call()
        .map_err(|e| format!("could not reach ipinfo.io: {e}"))?
        .into_string()
        .map_err(|e| format!("could not read the answer: {e}"))?;
    parse_ipinfo(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ipinfo() {
        let r = parse_ipinfo(r#"{"ip":"203.0.113.9","hostname":"h.example","city":"Ljubljana","region":"Ljubljana","country":"SI","org":"AS5603 Telekom Slovenije d.d.","timezone":"Europe/Ljubljana"}"#).unwrap();
        assert_eq!(r.ip, "203.0.113.9");
        assert_eq!(r.asn, "AS5603");
        assert_eq!(r.isp, "Telekom Slovenije d.d.");
        assert_eq!(r.country, "SI");
    }

    #[test]
    fn rejects_errors_and_garbage() {
        assert!(parse_ipinfo(r#"{"error":{"title":"Rate limit"}}"#).is_err());
        assert!(parse_ipinfo("<html>").is_err());
        assert!(parse_ipinfo("{}").is_err());
    }

    #[test]
    fn org_without_asn_is_kept_as_isp() {
        assert_eq!(parse_ipinfo(r#"{"ip":"1.2.3.4","org":"Some Network"}"#).unwrap().isp, "Some Network");
    }
}
