//! Hardware inventory for tickets and warranty lookups: model, serial number, BIOS,
//! CPU, memory modules, graphics and OS.

use crate::platform::{json_items, jstr, powershell};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct Cpu {
    pub name: String,
    pub cores: u32,
    pub threads: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemModule {
    pub slot: String,
    pub bytes: u64,
    pub mhz: Option<u32>,
    pub maker: String,
    pub part: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gpu {
    pub name: String,
    pub driver: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    pub manufacturer: String,
    pub model: String,
    pub serial: String,
    pub bios: String,
    pub board: String,
    pub os: String,
    pub os_installed: String,
    pub total_ram_bytes: u64,
    pub cpus: Vec<Cpu>,
    pub memory: Vec<MemModule>,
    pub gpus: Vec<Gpu>,
}

const SCRIPT: &str = r#"$cs=Get-CimInstance Win32_ComputerSystem; $bios=Get-CimInstance Win32_BIOS; $bb=Get-CimInstance Win32_BaseBoard; $os=Get-CimInstance Win32_OperatingSystem
[pscustomobject]@{
 Manufacturer=$cs.Manufacturer; Model=$cs.Model; TotalRam=[int64]$cs.TotalPhysicalMemory
 Serial=$bios.SerialNumber; Bios=("$($bios.Manufacturer) $($bios.SMBIOSBIOSVersion) $(if($bios.ReleaseDate){$bios.ReleaseDate.ToString('yyyy-MM-dd')})").Trim()
 Board=("$($bb.Manufacturer) $($bb.Product)").Trim()
 Os=("$($os.Caption) (build $($os.BuildNumber))"); Installed=$(if($os.InstallDate){$os.InstallDate.ToString('yyyy-MM-dd')})
 Cpu=@(Get-CimInstance Win32_Processor | ForEach-Object { [pscustomobject]@{Name=$_.Name.Trim();Cores=$_.NumberOfCores;Threads=$_.NumberOfLogicalProcessors} })
 Memory=@(Get-CimInstance Win32_PhysicalMemory | ForEach-Object { [pscustomobject]@{Slot=$_.DeviceLocator;Bytes=[int64]$_.Capacity;Mhz=$_.Speed;Maker=$_.Manufacturer;Part=("$($_.PartNumber)").Trim()} })
 Gpu=@(Get-CimInstance Win32_VideoController | ForEach-Object { [pscustomobject]@{Name=$_.Name;Driver=$_.DriverVersion} })
} | ConvertTo-Json -Depth 4 -Compress"#;

/// Placeholder serials that PC makers leave in the firmware.
fn clean_serial(s: &str) -> String {
    let l = s.trim().to_lowercase();
    if l.is_empty() || l.contains("o.e.m") || l == "default string" || l == "none" || l == "system serial number" || l.chars().all(|c| c == '0') {
        "(not set by the manufacturer)".into()
    } else {
        s.trim().to_string()
    }
}

/// Firmware often reports the literal text "None" or "Unknown" for empty fields.
fn clean(s: String) -> String {
    let t = s.trim();
    if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("unknown") || t.eq_ignore_ascii_case("not specified") {
        String::new()
    } else {
        t.to_string()
    }
}

fn list_of(v: &Value, k: &str) -> Vec<Value> {
    match v.get(k) {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => vec![],
        Some(o) => vec![o.clone()],
    }
}

pub fn parse_inventory(json: &str) -> Result<Inventory, String> {
    let items = json_items(json)?;
    let v = items.first().ok_or("no hardware data")?;
    let u = |x: &Value, k: &str| x.get(k).and_then(|n| n.as_u64());
    Ok(Inventory {
        manufacturer: jstr(v, "Manufacturer"),
        model: jstr(v, "Model"),
        serial: clean_serial(&jstr(v, "Serial")),
        bios: jstr(v, "Bios"),
        board: jstr(v, "Board"),
        os: jstr(v, "Os"),
        os_installed: jstr(v, "Installed"),
        total_ram_bytes: u(v, "TotalRam").unwrap_or(0),
        cpus: list_of(v, "Cpu")
            .iter()
            .map(|c| Cpu { name: jstr(c, "Name"), cores: u(c, "Cores").unwrap_or(0) as u32, threads: u(c, "Threads").unwrap_or(0) as u32 })
            .collect(),
        memory: list_of(v, "Memory")
            .iter()
            .map(|m| MemModule { slot: jstr(m, "Slot"), bytes: u(m, "Bytes").unwrap_or(0), mhz: u(m, "Mhz").map(|x| x as u32), maker: clean(jstr(m, "Maker")), part: clean(jstr(m, "Part")) })
            .collect(),
        gpus: list_of(v, "Gpu").iter().map(|g| Gpu { name: jstr(g, "Name"), driver: jstr(g, "Driver") }).collect(),
    })
}

impl Inventory {
    /// Plain text to paste into a ticket or warranty form.
    pub fn to_text(&self) -> String {
        let gb = |b: u64| format!("{:.0} GB", b as f64 / 1_073_741_824.0);
        let mut s = format!(
            "Computer: {} {}\nSerial number: {}\nMotherboard: {}\nBIOS: {}\nOS: {} (installed {})\nMemory: {} total\n",
            self.manufacturer, self.model, self.serial, self.board, self.bios, self.os, self.os_installed, gb(self.total_ram_bytes)
        );
        for c in &self.cpus {
            s.push_str(&format!("CPU: {} ({} cores, {} threads)\n", c.name, c.cores, c.threads));
        }
        for m in &self.memory {
            s.push_str(&format!(
                "RAM {}: {} {} {} {}\n",
                m.slot,
                gb(m.bytes),
                m.mhz.map(|x| format!("{x} MHz")).unwrap_or_default(),
                m.maker,
                m.part
            ));
        }
        for g in &self.gpus {
            s.push_str(&format!("Graphics: {} (driver {})\n", g.name, g.driver));
        }
        s
    }
}

pub fn read() -> Result<Inventory, String> {
    parse_inventory(&powershell(SCRIPT)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"Manufacturer":"LENOVO","Model":"ThinkPad T14","TotalRam":17179869184,"Serial":"PF3ABC12",
      "Bios":"LENOVO N3JET 2023-05-01","Board":"LENOVO 20XK","Os":"Microsoft Windows 11 Pro (build 22631)","Installed":"2024-01-10",
      "Cpu":[{"Name":"Intel Core i7","Cores":4,"Threads":8}],
      "Memory":[{"Slot":"DIMM A","Bytes":8589934592,"Mhz":3200,"Maker":"Samsung","Part":"M471"},{"Slot":"DIMM B","Bytes":8589934592,"Mhz":3200,"Maker":"Samsung","Part":"M471"}],
      "Gpu":{"Name":"Intel Iris Xe","Driver":"31.0.101"}}"#;

    #[test]
    fn parses_inventory_with_single_and_multiple_items() {
        let i = parse_inventory(SAMPLE).unwrap();
        assert_eq!(i.model, "ThinkPad T14");
        assert_eq!(i.serial, "PF3ABC12");
        assert_eq!(i.memory.len(), 2);
        assert_eq!(i.gpus.len(), 1);
        assert_eq!(i.cpus[0].threads, 8);
    }

    #[test]
    fn none_part_numbers_become_empty() {
        let j = r#"{"Manufacturer":"M","Model":"V","TotalRam":1,"Serial":"S","Memory":[{"Slot":"M1","Bytes":1073741824,"Mhz":null,"Maker":"Microsoft Corporation","Part":"None"}]}"#;
        let i = parse_inventory(j).unwrap();
        assert_eq!(i.memory[0].part, "");
        assert_eq!(i.memory[0].maker, "Microsoft Corporation");
    }

    #[test]
    fn placeholder_serials_are_not_presented_as_real() {
        assert!(clean_serial("To Be Filled By O.E.M.").contains("not set"));
        assert!(clean_serial("0000000000").contains("not set"));
        assert_eq!(clean_serial(" ABC123 "), "ABC123");
    }

    #[test]
    fn text_summary_has_the_warranty_essentials() {
        let t = parse_inventory(SAMPLE).unwrap().to_text();
        assert!(t.contains("Serial number: PF3ABC12"));
        assert!(t.contains("16 GB total"));
        assert!(t.contains("RAM DIMM A: 8 GB 3200 MHz"));
    }
}
