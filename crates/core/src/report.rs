use crate::disk::{self, Level, VolumeInfo};
use crate::net::{self, Check};
use crate::system::{self, human_bytes, SystemSummary};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

/// A snapshot you can attach to a ticket.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub generated_unix: u64,
    pub system: SystemSummary,
    pub volumes: Vec<VolumeInfo>,
    pub network_checks: Vec<Check>,
    pub diagnosis: String,
}

pub fn build() -> Report {
    let checks = net::network_doctor();
    let diagnosis = net::diagnose(&checks);
    Report {
        generated_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        system: system::summary(),
        volumes: disk::volumes(),
        network_checks: checks,
        diagnosis,
    }
}

impl Report {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("=== Kitbag report ===\n\n");
        s.push_str(&self.system.to_text());
        s.push_str("\nVolumes:\n");
        for v in &self.volumes {
            let flag = match v.level {
                Level::Ok => "",
                Level::Warn => "  <-- LOW SPACE",
                Level::Critical => "  <-- CRITICALLY LOW",
            };
            s.push_str(&format!(
                "  {} [{} {}] {} free of {} ({:.0}%){}\n",
                v.mount, v.fs, v.kind, human_bytes(v.free_bytes), human_bytes(v.total_bytes), v.percent_free, flag
            ));
        }
        s.push_str("\nNetwork checks:\n");
        for c in &self.network_checks {
            s.push_str(&format!(
                "  [{}] {} - {}\n",
                if c.ok { "OK " } else { "FAIL" },
                c.name,
                c.detail
            ));
        }
        s.push_str(&format!("\nDiagnosis: {}\n", self.diagnosis));
        s
    }
}
