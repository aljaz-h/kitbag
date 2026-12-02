//! Stress test: loads every processor core and a block of memory for a short, fixed time
//! while watching temperature and speed.
//!
//! * Processor: every core runs floating-point work. If the work done per second falls while
//!   the temperature climbs, the processor is slowing itself down to stay cool (thermal
//!   throttling), which is the usual reason a PC is fast for a minute and then crawls.
//! * Memory: a block (a quarter of the free memory, at most 1 GB) is filled with test
//!   patterns and read back, over and over. Any value that does not read back as written is
//!   counted as an error. Memory faults are a common cause of blue screens and corruption.
//!
//! Safe by design: fixed duration (default 20 s, `KITBAG_STRESS_SECS`, 5 to 300), cancel at
//! any time, and it stops by itself at 95 °C. It writes nothing to disk.

use crate::diag::{Finding, Series, ToolReport};
use crate::disk::Progress;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const TEMP_LIMIT: f32 = 95.0;

#[derive(Debug, Clone)]
pub struct Config {
    pub secs: u64,
    pub mem_bytes: usize,
    pub threads: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub threads: usize,
    pub secs_run: f64,
    /// Work done in each second, relative to the first second (100 = same speed).
    pub speed: Vec<f32>,
    pub temps: Vec<Option<f32>>,
    pub mem_bytes: usize,
    pub mem_passes: u64,
    pub mem_errors: u64,
    pub aborted_for_heat: bool,
    pub cancelled: bool,
}

// ------------------------------------------------------------------ memory test

/// Count the words that do not hold what `expect` says they should.
pub fn count_mismatches(buf: &[u64], expect: impl Fn(usize) -> u64) -> u64 {
    let mut errors = 0;
    for (i, slot) in buf.iter().enumerate() {
        // SAFETY: `slot` is a valid reference; the volatile read stops the compiler from
        // assuming the value is still what was written.
        let got = unsafe { std::ptr::read_volatile(slot) };
        if got != expect(i) {
            errors += 1;
        }
    }
    errors
}

fn fill(buf: &mut [u64], value: impl Fn(usize) -> u64) {
    for (i, slot) in buf.iter_mut().enumerate() {
        // SAFETY: valid, aligned, exclusive reference.
        unsafe { std::ptr::write_volatile(slot, value(i)) };
    }
}

/// One full pass over the buffer with each pattern. Returns the number of bad words.
pub fn memory_pass(buf: &mut [u64], stop: &AtomicBool) -> u64 {
    let mut errors = 0;
    let patterns: [&dyn Fn(usize) -> u64; 5] = [&|_| 0x0000_0000_0000_0000, &|_| 0xFFFF_FFFF_FFFF_FFFF, &|_| 0xAAAA_AAAA_AAAA_AAAA, &|_| 0x5555_5555_5555_5555, &|i| (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)];
    for pat in patterns {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        fill(buf, pat);
        errors += count_mismatches(buf, pat);
    }
    errors
}

// ------------------------------------------------------------------ processor load

fn burn(stop: &AtomicBool, counter: &AtomicU64) {
    let mut x = 1.000_001f64;
    while !stop.load(Ordering::Relaxed) {
        for _ in 0..20_000 {
            x = (x * 1.000_000_1 + 0.5).sqrt().sin().abs() + 1.0;
        }
        counter.fetch_add(20_000, Ordering::Relaxed);
    }
    black_box(x);
}

// ------------------------------------------------------------------ the run

pub fn run(cfg: &Config, p: &Progress, read_temp: &dyn Fn() -> Option<f32>) -> Outcome {
    let stop = Arc::new(AtomicBool::new(false));
    let counter = Arc::new(AtomicU64::new(0));
    let mem_errors = Arc::new(AtomicU64::new(0));
    let mem_passes = Arc::new(AtomicU64::new(0));
    let mut handles = Vec::new();

    for _ in 0..cfg.threads.max(1) {
        let (s, c) = (stop.clone(), counter.clone());
        if let Ok(h) = std::thread::Builder::new().name("stress cpu".into()).spawn(move || burn(&s, &c)) {
            handles.push(h);
        }
    }
    let words = cfg.mem_bytes / 8;
    if words > 0 {
        let (s, e, n) = (stop.clone(), mem_errors.clone(), mem_passes.clone());
        if let Ok(h) = std::thread::Builder::new().name("stress memory".into()).spawn(move || {
            let mut buf: Vec<u64> = Vec::new();
            if buf.try_reserve_exact(words).is_err() {
                return;
            }
            buf.resize(words, 0);
            while !s.load(Ordering::Relaxed) {
                let errs = memory_pass(&mut buf, &s);
                e.fetch_add(errs, Ordering::Relaxed);
                n.fetch_add(1, Ordering::Relaxed);
            }
        }) {
            handles.push(h);
        }
    }

    let began = Instant::now();
    let mut out = Outcome { threads: cfg.threads.max(1), mem_bytes: cfg.mem_bytes, ..Default::default() };
    let mut last_count = 0u64;
    let mut last_at = began;
    let mut first_rate = 0.0f64;
    while began.elapsed() < Duration::from_secs(cfg.secs) {
        std::thread::sleep(Duration::from_secs(1));
        let now = Instant::now();
        let total = counter.load(Ordering::Relaxed);
        let rate = (total - last_count) as f64 / now.duration_since(last_at).as_secs_f64().max(0.001);
        last_count = total;
        last_at = now;
        if first_rate == 0.0 {
            first_rate = rate.max(1.0);
        }
        out.speed.push((rate * 100.0 / first_rate) as f32);
        let t = read_temp();
        out.temps.push(t);
        p.tick(0);
        if t.is_some_and(|t| t >= TEMP_LIMIT) {
            out.aborted_for_heat = true;
            break;
        }
        if p.is_cancelled() {
            out.cancelled = true;
            break;
        }
    }
    stop.store(true, Ordering::Relaxed);
    for h in handles {
        let _ = h.join();
    }
    out.secs_run = began.elapsed().as_secs_f64();
    out.mem_errors = mem_errors.load(Ordering::Relaxed);
    out.mem_passes = mem_passes.load(Ordering::Relaxed);
    out
}

// ------------------------------------------------------------------ judging

fn avg(v: &[f32]) -> f32 {
    if v.is_empty() {
        0.0
    } else {
        v.iter().sum::<f32>() / v.len() as f32
    }
}

pub fn judge(o: &Outcome) -> Vec<Finding> {
    let mut v = Vec::new();
    let peak = o.temps.iter().flatten().cloned().reduce(f32::max);
    let first_temp = o.temps.iter().flatten().next().copied();

    if o.mem_errors > 0 {
        v.push(
            Finding::bad("Memory errors found", format!("{} value(s) did not read back as written in {} pass(es) over {} MB.", o.mem_errors, o.mem_passes, o.mem_bytes / 1_048_576))
                .advice("Faulty memory causes blue screens, crashes and corrupted files. Remove all but one memory stick and repeat per stick to find the bad one, reseat the sticks, and confirm with a boot-time test such as MemTest86 before replacing.")
                .guide("blue-screen"),
        );
    } else if o.mem_bytes > 0 && o.mem_passes > 0 {
        v.push(Finding::ok("Memory", format!("{} MB passed {} full pass(es) of 5 patterns with no errors. A short test cannot prove memory is perfect; it catches the common faults.", o.mem_bytes / 1_048_576, o.mem_passes)));
    } else if o.mem_bytes > 0 {
        v.push(Finding::unknown("Memory", "The test did not complete a full pass in the time available."));
    } else {
        v.push(Finding::unknown("Memory", "Not tested (not enough free memory to test safely)."));
    }

    if o.aborted_for_heat {
        v.push(Finding::bad("Stopped: the processor reached a dangerous temperature", format!("Reached {:.0} °C after {:.0} seconds, so the test was stopped to protect it.", peak.unwrap_or(0.0), o.secs_run)).advice("Cooling is not coping. Clean the fans and vents, check the fan spins and the heatsink is seated, and replace dried thermal paste.").page("SysTemps").guide("overheating"));
    } else if let Some(p) = peak {
        if p >= 90.0 {
            v.push(Finding::bad("Very hot under load", format!("Peaked at {p:.0} °C.")).advice("Clean the fans and vents and check cooling. Sustained heat like this shortens the life of the hardware and slows the PC.").page("SysTemps").guide("overheating"));
        } else if p >= 80.0 {
            v.push(Finding::warn("Hot under load", format!("Peaked at {p:.0} °C.")).advice("Within limits for many laptops, but a desktop at this temperature usually needs its fans cleaned or its cooler checked.").page("SysTemps"));
        } else {
            v.push(Finding::ok("Temperature", format!("Peaked at {p:.0} °C under full load.")));
        }
    } else {
        v.push(Finding::unknown("Temperature", "No temperature sensor could be read, so heat could not be judged. Run Kitbag as administrator or add a LibreHardwareMonitor sensor (see Temperatures)."));
    }

    // Did the processor slow down?
    if o.speed.len() >= 8 {
        let q = o.speed.len() / 4;
        let early = avg(&o.speed[1..=q.max(1)]);
        let late = avg(&o.speed[o.speed.len() - q..]);
        let drop = if early > 0.0 { (early - late) * 100.0 / early } else { 0.0 };
        let heat_rise = match (first_temp, peak) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        };
        let hot = peak.is_some_and(|p| p >= 80.0) || heat_rise >= 15.0;
        if drop >= 20.0 && hot {
            v.push(Finding::bad("The processor slows down when hot (thermal throttling)", format!("Speed fell by {drop:.0}% during the test while the temperature rose to {:.0} °C.", peak.unwrap_or(0.0))).advice("This is why the PC is quick at first and then slow. Clean dust from the fans and vents, check the fan runs, and replace the thermal paste. On a laptop, use a hard surface.").page("SysTemps").guide("overheating"));
        } else if drop >= 20.0 {
            v.push(Finding::warn("Speed fell during the test", format!("Speed fell by {drop:.0}% without a high temperature.")).advice("Check that Windows is not on the Power saver plan, that a laptop is plugged in, and for a power limit in the BIOS. Background tasks can also steal time."));
        } else {
            v.push(Finding::ok("Speed under load", format!("Held steady ({drop:.0}% change).")));
        }
    }
    v
}

fn config_from_env() -> Config {
    let secs = std::env::var("KITBAG_STRESS_SECS").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(20).clamp(5, 300);
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let free = sys.available_memory() as usize;
    let default_mem = (free / 4).min(1 << 30);
    let mem = std::env::var("KITBAG_STRESS_MB").ok().and_then(|s| s.parse::<usize>().ok()).map(|mb| (mb << 20).min(free / 2)).unwrap_or(default_mem);
    Config { secs, mem_bytes: if mem >= 32 << 20 { mem } else { 0 }, threads: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2) }
}

pub fn report(p: &Progress) -> Result<ToolReport, String> {
    let cfg = config_from_env();
    let out = run(&cfg, p, &|| crate::temps::read().of(crate::temps::Kind::Cpu).iter().map(|r| r.celsius).reduce(f32::max));
    let mut r = ToolReport::new("Stress test");
    r.findings = judge(&out);
    if out.cancelled {
        r.summary = "Cancelled before the end, so the results below are partial.".into();
    }
    if out.speed.len() >= 2 {
        r.series.push(Series { name: "Processor speed".into(), unit: "% of start".into(), values: out.speed.clone(), max: 120.0 });
    }
    let temps: Vec<f32> = out.temps.iter().flatten().cloned().collect();
    if temps.len() >= 2 {
        r.series.push(Series { name: "Processor temperature".into(), unit: "°C".into(), values: temps, max: 110.0 });
    }
    r.notes.push(format!("Ran {} thread(s) for {:.0} seconds with {} MB of memory under test. Set KITBAG_STRESS_SECS (5-300) for a longer run. Stops by itself at {TEMP_LIMIT:.0} °C.", out.threads, out.secs_run, out.mem_bytes / 1_048_576));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Severity;

    #[test]
    fn healthy_memory_has_no_mismatches() {
        let mut buf = vec![0u64; 4096];
        assert_eq!(memory_pass(&mut buf, &AtomicBool::new(false)), 0);
    }

    #[test]
    fn mismatches_are_counted() {
        let mut buf = vec![7u64; 100];
        buf[3] = 8;
        buf[50] = 9;
        assert_eq!(count_mismatches(&buf, |_| 7), 2);
    }

    #[test]
    fn a_short_run_completes_and_reports_speed() {
        let p = Progress::new();
        let o = run(&Config { secs: 2, mem_bytes: 2 << 20, threads: 2 }, &p, &|| None);
        assert_eq!(o.mem_errors, 0);
        assert!(o.mem_passes >= 1);
        assert!(!o.speed.is_empty());
        assert!((o.secs_run - 2.0).abs() < 1.5);
    }

    #[test]
    fn cancel_stops_early() {
        let p = Progress::new();
        p.cancel();
        let o = run(&Config { secs: 30, mem_bytes: 0, threads: 1 }, &p, &|| None);
        assert!(o.cancelled);
        assert!(o.secs_run < 5.0);
    }

    #[test]
    fn heat_aborts_the_run() {
        let o = run(&Config { secs: 30, mem_bytes: 0, threads: 1 }, &Progress::new(), &|| Some(97.0));
        assert!(o.aborted_for_heat);
        assert!(judge(&o).iter().any(|f| f.severity == Severity::Bad && f.title.starts_with("Stopped")));
    }

    fn outcome(speed: Vec<f32>, temps: Vec<Option<f32>>) -> Outcome {
        Outcome { threads: 4, secs_run: speed.len() as f64, speed, temps, mem_bytes: 64 << 20, mem_passes: 3, ..Default::default() }
    }

    #[test]
    fn throttling_needs_a_speed_drop_and_heat() {
        let speed: Vec<f32> = (0..20).map(|i| if i < 8 { 100.0 } else { 60.0 }).collect();
        let temps: Vec<Option<f32>> = (0..20).map(|i| Some(55.0 + i as f32 * 2.0)).collect();
        let v = judge(&outcome(speed.clone(), temps));
        assert!(v.iter().any(|f| f.title.contains("thermal throttling")));
        let cool: Vec<Option<f32>> = (0..20).map(|_| Some(50.0)).collect();
        let v = judge(&outcome(speed, cool));
        assert!(v.iter().any(|f| f.title == "Speed fell during the test"));
        assert!(!v.iter().any(|f| f.title.contains("thermal")));
    }

    #[test]
    fn steady_and_cool_is_fine_and_memory_errors_are_bad() {
        let v = judge(&outcome(vec![100.0; 20], vec![Some(60.0); 20]));
        assert!(v.iter().all(|f| f.severity == Severity::Ok), "{v:?}");
        let mut o = outcome(vec![100.0; 20], vec![Some(60.0); 20]);
        o.mem_errors = 12;
        assert!(judge(&o).iter().any(|f| f.severity == Severity::Bad && f.title == "Memory errors found"));
    }

    #[test]
    fn no_sensor_is_unknown_not_ok() {
        let v = judge(&outcome(vec![100.0; 10], vec![None; 10]));
        assert!(v.iter().any(|f| f.title == "Temperature" && f.severity == Severity::Unknown));
    }
}
