use serde::Serialize;
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub fs: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemSummary {
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub uptime_secs: u64,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub ram_total_bytes: u64,
    pub ram_used_bytes: u64,
    pub disks: Vec<DiskInfo>,
}

pub fn summary() -> SystemSummary {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    let disks = Disks::new_with_refreshed_list();

    SystemSummary {
        hostname: System::host_name().unwrap_or_else(|| "unknown".into()),
        os: System::long_os_version().unwrap_or_else(|| "unknown".into()),
        kernel: System::kernel_version().unwrap_or_else(|| "unknown".into()),
        uptime_secs: System::uptime(),
        cpu_brand: sys.cpus().first().map(|c| c.brand().to_string()).unwrap_or_default(),
        cpu_cores: sys.cpus().len(),
        ram_total_bytes: sys.total_memory(),
        ram_used_bytes: sys.used_memory(),
        disks: disks
            .iter()
            .map(|d| DiskInfo {
                name: d.name().to_string_lossy().into_owned(),
                mount: d.mount_point().to_string_lossy().into_owned(),
                fs: d.file_system().to_string_lossy().into_owned(),
                total_bytes: d.total_space(),
                free_bytes: d.available_space(),
            })
            .collect(),
    }
}

/// Top processes by memory use.
pub fn top_processes(limit: usize) -> Vec<ProcInfo> {
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let mut v: Vec<ProcInfo> = sys
        .processes()
        .iter()
        .map(|(pid, p)| ProcInfo {
            pid: pid.as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            memory_bytes: p.memory(),
        })
        .collect();
    v.sort_by(|a, b| b.memory_bytes.cmp(&a.memory_bytes));
    v.truncate(limit);
    v
}

#[derive(Debug, Clone, Serialize)]
pub struct IoProc {
    pub pid: u32,
    pub name: String,
    pub read_bytes: u64,
    pub written_bytes: u64,
}

/// Which processes are hitting the disk right now: samples disk activity over
/// `sample` and returns the busiest ones (bytes read + written during the sample).
pub fn top_io_processes(sample: std::time::Duration, limit: usize) -> Vec<IoProc> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate};
    let mut sys = System::new();
    let kind = ProcessRefreshKind::nothing().with_disk_usage();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    std::thread::sleep(sample);
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let mut v: Vec<IoProc> = sys
        .processes()
        .iter()
        .map(|(pid, p)| {
            let u = p.disk_usage();
            IoProc {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                read_bytes: u.read_bytes,
                written_bytes: u.written_bytes,
            }
        })
        .filter(|p| p.read_bytes + p.written_bytes > 0)
        .collect();
    v.sort_by(|a, b| (b.read_bytes + b.written_bytes).cmp(&(a.read_bytes + a.written_bytes)));
    v.truncate(limit);
    v
}

pub fn human_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{v:.1} {}", U[i])
}

pub fn human_duration(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, (secs % 86400) / 3600, (secs % 3600) / 60);
    format!("{d}d {h}h {m}m")
}

impl SystemSummary {
    pub fn to_text(&self) -> String {
        let mut s = format!(
            "Host:    {}\nOS:      {}\nKernel:  {}\nUptime:  {}\nCPU:     {} ({} cores)\nRAM:     {} used of {}\n",
            self.hostname, self.os, self.kernel, human_duration(self.uptime_secs),
            self.cpu_brand, self.cpu_cores,
            human_bytes(self.ram_used_bytes), human_bytes(self.ram_total_bytes),
        );
        s.push_str("Disks:\n");
        for d in &self.disks {
            s.push_str(&format!(
                "  {} [{}] {} free of {}\n",
                d.mount, d.fs, human_bytes(d.free_bytes), human_bytes(d.total_bytes)
            ));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting() {
        assert_eq!(human_bytes(0), "0.0 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
        assert_eq!(human_duration(90061), "1d 1h 1m");
    }

    #[test]
    fn summary_runs() {
        let s = summary();
        assert!(s.cpu_cores > 0);
        assert!(s.ram_total_bytes > 0);
    }
}

/// One live reading of processor and memory load, both 0..=100.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveSample {
    pub cpu_percent: f32,
    pub mem_percent: f32,
}

/// Keeps a `System` around so CPU load can be measured between readings.
pub struct LiveSampler {
    sys: System,
}

impl LiveSampler {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        Self { sys }
    }

    /// Call about once a second. The first call after `new` may read low.
    pub fn sample(&mut self) -> LiveSample {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let total = self.sys.total_memory().max(1) as f32;
        LiveSample {
            cpu_percent: self.sys.global_cpu_usage().clamp(0.0, 100.0),
            mem_percent: (self.sys.used_memory() as f32 / total * 100.0).clamp(0.0, 100.0),
        }
    }
}

impl Default for LiveSampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    fn live_sample_is_in_range() {
        let mut s = LiveSampler::new();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let a = s.sample();
        assert!((0.0..=100.0).contains(&a.cpu_percent));
        assert!(a.mem_percent > 0.0 && a.mem_percent <= 100.0);
    }
}
