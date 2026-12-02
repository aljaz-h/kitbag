//! One-click fixes for common Windows problems. Each fix is a fixed list of commands run
//! without a shell; nothing here builds a command line from user input.

use serde::Serialize;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct Repair {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub needs_admin: bool,
    pub needs_reboot: bool,
    /// Can take many minutes.
    pub slow: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepairResult {
    pub id: String,
    pub ok: bool,
    pub output: String,
}

pub fn all() -> Vec<Repair> {
    vec![
        Repair { id: "flush-dns", title: "Flush DNS cache", description: "Clears remembered website addresses. Try this when a site will not load or points to an old address.", needs_admin: false, needs_reboot: false, slow: false },
        Repair { id: "renew-ip", title: "Release and renew IP address", description: "Drops and re-requests the network address from the router. The connection briefly disconnects.", needs_admin: true, needs_reboot: false, slow: false },
        Repair { id: "restart-explorer", title: "Restart Windows Explorer", description: "Restarts the taskbar, Start menu and file windows. Fixes a frozen taskbar or desktop. Open folder windows close.", needs_admin: false, needs_reboot: false, slow: false },
        Repair { id: "clear-print-queue", title: "Clear stuck print jobs", description: "Stops the print service, deletes ALL queued print jobs, and starts it again.", needs_admin: true, needs_reboot: false, slow: false },
        Repair { id: "reset-winsock", title: "Reset Winsock", description: "Repairs the network software layer when internet fails on a connected PC (often after malware or VPN removal).", needs_admin: true, needs_reboot: true, slow: false },
        Repair { id: "reset-tcpip", title: "Reset TCP/IP stack", description: "Resets network settings to defaults (static IP and DNS settings on adapters may be cleared).", needs_admin: true, needs_reboot: true, slow: false },
        Repair { id: "sfc", title: "System File Checker (sfc /scannow)", description: "Scans Windows system files and repairs damaged ones.", needs_admin: true, needs_reboot: false, slow: true },
        Repair { id: "dism", title: "Repair Windows image (DISM)", description: "Repairs the Windows component store. Needs internet. Run this before sfc if sfc cannot fix files.", needs_admin: true, needs_reboot: false, slow: true },
    ]
}

type Step = (&'static str, &'static [&'static str]);

fn steps(id: &str) -> Option<Vec<Step>> {
    Some(match id {
        "flush-dns" => vec![("ipconfig", &["/flushdns"])],
        "renew-ip" => vec![("ipconfig", &["/release"]), ("ipconfig", &["/renew"])],
        "restart-explorer" => vec![("taskkill", &["/f", "/im", "explorer.exe"]), ("cmd", &["/c", "start", "", "explorer.exe"])],
        "clear-print-queue" => vec![
            ("net", &["stop", "spooler", "/y"]),
            ("powershell", &["-NoProfile", "-NonInteractive", "-Command", "Remove-Item \"$env:SystemRoot\\System32\\spool\\PRINTERS\\*\" -Force -ErrorAction SilentlyContinue"]),
            ("net", &["start", "spooler"]),
        ],
        "reset-winsock" => vec![("netsh", &["winsock", "reset"])],
        "reset-tcpip" => vec![("netsh", &["int", "ip", "reset"])],
        "sfc" => vec![("sfc", &["/scannow"])],
        "dism" => vec![("DISM", &["/Online", "/Cleanup-Image", "/RestoreHealth"])],
        _ => return None,
    })
}

/// Some Windows tools (sfc, DISM) write UTF-16; drop the NUL bytes so it reads as text.
pub fn decode_output(bytes: &[u8]) -> String {
    let cleaned: Vec<u8> = if bytes.contains(&0) { bytes.iter().copied().filter(|b| *b != 0).collect() } else { bytes.to_vec() };
    String::from_utf8_lossy(&cleaned).replace('\r', "")
}

#[cfg(windows)]
fn run_step(program: &str, args: &[&str]) -> (bool, String) {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(program);
    c.args(args).creation_flags(0x0800_0000);
    match c.output() {
        Ok(o) => {
            let mut text = decode_output(&o.stdout);
            text.push_str(&decode_output(&o.stderr));
            (o.status.success(), text)
        }
        Err(e) => (false, format!("{program}: {e}")),
    }
}

/// Is kitbag running with administrator rights? (`net session` only works for admins.)
pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        run_step("net", &["session"]).0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn run(id: &str) -> Result<RepairResult, String> {
    let list = steps(id).ok_or_else(|| format!("unknown fix: {id}"))?;
    crate::policy::require_changes_allowed(&format!("fix: {id}"))?;
    #[cfg(windows)]
    {
        crate::audit::record("fix", id, "started");
        let mut ok = true;
        let mut output = String::new();
        for (prog, args) in list {
            let (good, text) = run_step(prog, args);
            ok &= good;
            output.push_str(&format!("> {} {}\n{}\n", prog, args.join(" "), text.trim()));
        }
        crate::audit::record("fix", id, if ok { "ok" } else { "failed" });
        Ok(RepairResult { id: id.to_string(), ok, output })
    }
    #[cfg(not(windows))]
    {
        let _ = (list, Command::new("true"));
        Err("Repairs change Windows settings and are only available on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_fix_has_steps_and_ids_are_unique() {
        let all = all();
        let ids: HashSet<_> = all.iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), all.len());
        for r in &all {
            assert!(steps(r.id).is_some(), "{} has no steps", r.id);
        }
        assert!(steps("format-c").is_none());
    }

    #[test]
    fn dangerous_fixes_need_admin_and_say_so() {
        for r in all() {
            if r.id.starts_with("reset-") || r.id == "sfc" || r.id == "dism" || r.id == "clear-print-queue" {
                assert!(r.needs_admin, "{}", r.id);
            }
        }
        assert!(all().iter().find(|r| r.id == "clear-print-queue").unwrap().description.contains("ALL"));
    }

    #[test]
    fn decodes_utf16_style_output() {
        let wide: Vec<u8> = "Beginning scan\r\n".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(decode_output(&wide), "Beginning scan\n");
        assert_eq!(decode_output(b"plain"), "plain");
    }

    #[test]
    fn unknown_fix_is_an_error() {
        assert!(run("nope").unwrap_err().contains("unknown"));
    }
}
