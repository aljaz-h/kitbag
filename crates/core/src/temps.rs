//! Temperatures of the processor, graphics card, drives and board.
//!
//! Windows has no built-in way to read per-core CPU temperatures without a
//! kernel driver, and Kitbag deliberately ships none. What is read instead:
//!
//! * ACPI thermal zones (Windows performance counters) - present on many PCs,
//!   usually a board or CPU zone rather than individual cores;
//! * drive temperatures from the storage reliability counters;
//! * NVIDIA graphics cards through `nvidia-smi` when it is installed;
//! * everything LibreHardwareMonitor or OpenHardwareMonitor publish, if one of
//!   them happens to be running (this gives real per-core and AMD/Intel GPU values);
//! * the operating system's own sensors on Linux and macOS (used when developing).

use crate::platform::{json_items, jstr, powershell, run_capture};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Kind {
    Cpu,
    Gpu,
    Disk,
    Board,
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Cpu => "Processor",
            Kind::Gpu => "Graphics",
            Kind::Disk => "Drives",
            Kind::Board => "Board & chipset",
            Kind::Other => "Other sensors",
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reading {
    pub kind: Kind,
    pub name: String,
    pub celsius: f32,
    /// Where the value came from, so a doubtful number can be traced.
    pub source: String,
    /// Temperature the device itself calls too hot, when it says so.
    pub limit: Option<f32>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TempReport {
    pub readings: Vec<Reading>,
    pub notes: Vec<String>,
}

/// How worried to be about a reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heat {
    Cool,
    Warm,
    Hot,
}

pub fn heat(r: &Reading) -> Heat {
    let (warm, hot) = match r.kind {
        Kind::Cpu => (75.0, 90.0),
        Kind::Gpu => (75.0, 87.0),
        Kind::Disk => (55.0, 65.0),
        Kind::Board | Kind::Other => (65.0, 80.0),
    };
    // A limit reported by the device itself wins when it is lower.
    let hot = r.limit.map(|l| l.min(hot).max(warm + 5.0)).unwrap_or(hot);
    if r.celsius >= hot {
        Heat::Hot
    } else if r.celsius >= warm {
        Heat::Warm
    } else {
        Heat::Cool
    }
}

fn plausible(c: f32) -> bool {
    c.is_finite() && c > 0.0 && c < 150.0
}

/// Work out what a sensor measures from its name or identifier.
pub fn classify(text: &str) -> Kind {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["gpu", "nvidia", "radeon", "amdgpu", "nouveau", "graphics"]) {
        Kind::Gpu
    } else if has(&["nvme", "ssd", "hdd", "drivetemp", "disk", "composite", "storage"]) {
        Kind::Disk
    } else if has(&["cpu", "core", "package", "tctl", "tdie", "k10temp", "coretemp", "processor", "ccd"]) {
        Kind::Cpu
    } else if has(&["lpc", "motherboard", "board", "chipset", "pch", "system", "acpitz", "thermal zone", "tz"]) {
        Kind::Board
    } else {
        Kind::Other
    }
}

/// Kelvin to Celsius.
fn kelvin(k: f64) -> f32 {
    (k - 273.15) as f32
}

fn num(v: &serde_json::Value, k: &str) -> Option<f64> {
    match v.get(k)? {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn items_of(v: Option<&serde_json::Value>) -> Vec<serde_json::Value> {
    match v {
        Some(serde_json::Value::Array(a)) => a.clone(),
        Some(serde_json::Value::Object(o)) => vec![serde_json::Value::Object(o.clone())],
        _ => vec![],
    }
}

/// Parse the combined Windows script output.
pub fn parse_windows(json: &str) -> Result<Vec<Reading>, String> {
    let root = json_items(json)?;
    let Some(root) = root.first() else { return Ok(vec![]) };
    let mut out = Vec::new();

    for z in items_of(root.get("zones")) {
        // HighPrecisionTemperature is in tenths of a kelvin and is the better number.
        let c = num(&z, "HighPrecisionTemperature")
            .filter(|v| *v > 0.0)
            .map(|v| kelvin(v / 10.0))
            .or_else(|| num(&z, "Temperature").filter(|v| *v > 0.0).map(kelvin));
        if let Some(c) = c.filter(|c| plausible(*c)) {
            let raw = jstr(&z, "Name");
            let name = raw.trim_start_matches('\\').trim().to_string();
            out.push(Reading {
                kind: match classify(&name) {
                    Kind::Other => Kind::Board,
                    k => k,
                },
                name: format!("Thermal zone {}", if name.is_empty() { "?" } else { &name }),
                celsius: c,
                source: "ACPI thermal zone".into(),
                limit: None,
            });
        }
    }

    for d in items_of(root.get("disks")) {
        if let Some(c) = num(&d, "Temp").map(|v| v as f32).filter(|c| plausible(*c)) {
            out.push(Reading {
                kind: Kind::Disk,
                name: jstr(&d, "Name"),
                celsius: c,
                source: "Windows storage counters".into(),
                limit: num(&d, "Max").map(|v| v as f32).filter(|m| plausible(*m)),
            });
        }
    }

    for s in items_of(root.get("lhm")) {
        if let Some(c) = num(&s, "Value").map(|v| v as f32).filter(|c| plausible(*c)) {
            let id = jstr(&s, "Identifier");
            let name = jstr(&s, "Name");
            let kind = match classify(&id) {
                Kind::Other => classify(&name),
                k => k,
            };
            out.push(Reading { kind, name, celsius: c, source: "LibreHardwareMonitor".into(), limit: None });
        }
    }
    Ok(out)
}

/// `nvidia-smi --query-gpu=name,temperature.gpu --format=csv,noheader,nounits`
pub fn parse_nvidia_smi(text: &str) -> Vec<Reading> {
    text.lines()
        .filter_map(|l| {
            let (name, temp) = l.rsplit_once(',')?;
            let c: f32 = temp.trim().parse().ok()?;
            plausible(c).then(|| Reading {
                kind: Kind::Gpu,
                name: name.trim().to_string(),
                celsius: c,
                source: "nvidia-smi".into(),
                limit: None,
            })
        })
        .collect()
}

const WINDOWS_SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$zones = @(Get-CimInstance Win32_PerfFormattedData_Counters_ThermalZoneInformation | Select-Object Name, Temperature, HighPrecisionTemperature)
$disks = @(Get-PhysicalDisk | ForEach-Object { $c = $_ | Get-StorageReliabilityCounter; [pscustomobject]@{ Name = $_.FriendlyName; Temp = $c.Temperature; Max = $c.TemperatureMax } })
$lhm = @()
foreach ($ns in 'root/LibreHardwareMonitor', 'root/OpenHardwareMonitor') {
  $lhm += @(Get-CimInstance -Namespace $ns -ClassName Sensor | Where-Object { $_.SensorType -eq 'Temperature' } | Select-Object Name, Value, Identifier)
}
[pscustomobject]@{ zones = $zones; disks = $disks; lhm = $lhm } | ConvertTo-Json -Depth 4 -Compress
"#;

fn os_sensors() -> Vec<Reading> {
    let comps = sysinfo::Components::new_with_refreshed_list();
    comps
        .iter()
        .filter_map(|c| {
            let t = c.temperature()?;
            plausible(t).then(|| Reading {
                kind: classify(c.label()),
                name: c.label().to_string(),
                celsius: t,
                source: "operating system".into(),
                limit: c.critical().filter(|m| plausible(*m)),
            })
        })
        .collect()
}

/// Remove exact duplicates (same name and kind), keeping the first.
fn dedupe(v: Vec<Reading>) -> Vec<Reading> {
    let mut out: Vec<Reading> = Vec::new();
    for r in v {
        if !out.iter().any(|o| o.kind == r.kind && o.name == r.name) {
            out.push(r);
        }
    }
    out
}

pub fn read() -> TempReport {
    let mut readings = Vec::new();
    let mut notes = Vec::new();

    if cfg!(windows) {
        match powershell(WINDOWS_SCRIPT).and_then(|t| parse_windows(&t)) {
            Ok(v) => readings.extend(v),
            Err(e) => notes.push(format!("Could not query Windows sensors: {e}")),
        }
    }
    readings.extend(os_sensors());

    if !readings.iter().any(|r| r.kind == Kind::Gpu) {
        if let Ok(t) = run_capture("nvidia-smi", &["--query-gpu=name,temperature.gpu", "--format=csv,noheader,nounits"]) {
            readings.extend(parse_nvidia_smi(&t));
        }
    }

    let readings = dedupe(readings);
    let any = |k: Kind| readings.iter().any(|r| r.kind == k);
    if cfg!(windows) {
        if !any(Kind::Cpu) {
            notes.push(
                "No processor temperature is available. Windows does not expose per-core temperatures without a driver, \
                 and many PCs report no thermal zone either. Run LibreHardwareMonitor (or OpenHardwareMonitor) and keep it \
                 open: Kitbag reads its sensors automatically."
                    .into(),
            );
        }
        if !any(Kind::Gpu) {
            notes.push("No graphics temperature found. NVIDIA cards are read through nvidia-smi when it is installed; AMD and Intel need LibreHardwareMonitor.".into());
        }
        if !any(Kind::Disk) {
            notes.push("No drive temperature found. Some drives and USB enclosures do not report one, and some need administrator rights.".into());
        }
    }
    TempReport { readings, notes }
}

impl TempReport {
    pub fn hottest(&self) -> Option<&Reading> {
        self.readings.iter().max_by(|a, b| a.celsius.total_cmp(&b.celsius))
    }

    pub fn of(&self, k: Kind) -> Vec<&Reading> {
        self.readings.iter().filter(|r| r.kind == k).collect()
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for kind in [Kind::Cpu, Kind::Gpu, Kind::Disk, Kind::Board, Kind::Other] {
            let rows = self.of(kind);
            if rows.is_empty() {
                continue;
            }
            s.push_str(&format!("{}\n", kind.label()));
            for r in rows {
                let flag = match heat(r) {
                    Heat::Cool => "",
                    Heat::Warm => "  warm",
                    Heat::Hot => "  HOT",
                };
                s.push_str(&format!("  {:<36} {:>5.1} C{}   ({})\n", r.name, r.celsius, flag, r.source));
            }
            s.push('\n');
        }
        if self.readings.is_empty() {
            s.push_str("No temperature sensors could be read.\n\n");
        }
        for n in &self.notes {
            s.push_str(&format!("Note: {n}\n"));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_sensor_names() {
        assert_eq!(classify("/intelcpu/0/temperature/0"), Kind::Cpu);
        assert_eq!(classify("/gpu-nvidia/0/temperature/0"), Kind::Gpu);
        assert_eq!(classify("nvme Composite"), Kind::Disk);
        assert_eq!(classify("k10temp Tctl"), Kind::Cpu);
        assert_eq!(classify("amdgpu edge"), Kind::Gpu);
        assert_eq!(classify("/lpc/nct6798d/temperature/2"), Kind::Board);
        assert_eq!(classify("mystery"), Kind::Other);
    }

    #[test]
    fn parses_windows_output() {
        let json = r#"{"zones":[{"Name":"\\_TZ.TZ00","Temperature":318,"HighPrecisionTemperature":3181}],
            "disks":[{"Name":"Samsung SSD 980","Temp":41,"Max":85},{"Name":"No temp","Temp":null,"Max":null}],
            "lhm":[{"Name":"CPU Package","Value":63.5,"Identifier":"/amdcpu/0/temperature/2"},
                   {"Name":"GPU Core","Value":55,"Identifier":"/gpu-amd/0/temperature/0"}]}"#;
        let r = parse_windows(json).unwrap();
        assert_eq!(r.len(), 4);
        let z = &r[0];
        assert!((z.celsius - 45.0).abs() < 0.1, "{}", z.celsius); // 318.1 K
        assert_eq!(z.kind, Kind::Board);
        assert_eq!(r[1].name, "Samsung SSD 980");
        assert_eq!(r[1].limit, Some(85.0));
        assert_eq!(r[2].kind, Kind::Cpu);
        assert_eq!(r[3].kind, Kind::Gpu);
    }

    #[test]
    fn single_items_and_empty_output_work() {
        let one = r#"{"zones":{"Name":"TZ","Temperature":300},"disks":[],"lhm":[]}"#;
        assert_eq!(parse_windows(one).unwrap().len(), 1);
        assert!(parse_windows("").unwrap().is_empty());
        assert!(parse_windows(r#"{"zones":[],"disks":[],"lhm":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn rejects_nonsense_values() {
        let json = r#"{"zones":[{"Name":"a","Temperature":0}],"disks":[{"Name":"d","Temp":0},{"Name":"e","Temp":900}],"lhm":[{"Name":"x","Value":-5,"Identifier":"/cpu"}]}"#;
        assert!(parse_windows(json).unwrap().is_empty());
    }

    #[test]
    fn parses_nvidia_smi() {
        let r = parse_nvidia_smi("NVIDIA GeForce RTX 3070, 61\nNVIDIA, Foo, 70\nbroken line\n");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].name, "NVIDIA GeForce RTX 3070");
        assert_eq!(r[0].celsius, 61.0);
        assert_eq!(r[1].name, "NVIDIA, Foo");
    }

    #[test]
    fn heat_levels_respect_kind_and_device_limit() {
        let mk = |kind, c, limit| Reading { kind, name: "x".into(), celsius: c, source: String::new(), limit };
        assert_eq!(heat(&mk(Kind::Cpu, 50.0, None)), Heat::Cool);
        assert_eq!(heat(&mk(Kind::Cpu, 80.0, None)), Heat::Warm);
        assert_eq!(heat(&mk(Kind::Cpu, 92.0, None)), Heat::Hot);
        assert_eq!(heat(&mk(Kind::Disk, 60.0, None)), Heat::Warm);
        assert_eq!(heat(&mk(Kind::Disk, 70.0, None)), Heat::Hot);
        // a drive that says 70 is its limit is hot well before 65
        assert_eq!(heat(&mk(Kind::Disk, 66.0, Some(70.0))), Heat::Hot);
    }

    #[test]
    fn report_text_and_hottest() {
        let rep = TempReport {
            readings: vec![
                Reading { kind: Kind::Cpu, name: "CPU Package".into(), celsius: 92.0, source: "t".into(), limit: None },
                Reading { kind: Kind::Disk, name: "SSD".into(), celsius: 40.0, source: "t".into(), limit: None },
            ],
            notes: vec!["hello".into()],
        };
        assert_eq!(rep.hottest().unwrap().name, "CPU Package");
        let t = rep.to_text();
        assert!(t.contains("HOT") && t.contains("Drives") && t.contains("Note: hello"));
    }

    #[test]
    fn read_never_panics() {
        let r = read();
        for x in &r.readings {
            assert!(plausible(x.celsius));
        }
    }
}
