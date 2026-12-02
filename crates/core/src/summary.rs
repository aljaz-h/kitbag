//! A plain-language summary of a PC check-up for the person who owns the PC: what was
//! checked, what was found, what was done and what to do next, with the technical report
//! attached underneath for whoever wants it.

use crate::audit::Entry;
use crate::healthreport::{Health, HealthReport};
use crate::store::Note;
use crate::timefmt;

fn overall_sentence(h: Health) -> &'static str {
    match h {
        Health::Good => "Your computer is in good health.",
        Health::Warning => "Your computer works, but a few things need attention.",
        Health::Bad => "Your computer has problems that should be fixed soon.",
        Health::Unknown => "We could not check everything, so we cannot give a full verdict.",
    }
}

fn word(h: Health) -> &'static str {
    match h {
        Health::Good => "Good",
        Health::Warning => "Needs attention",
        Health::Bad => "Problem",
        Health::Unknown => "Not checked",
    }
}

/// What was done on this PC, in words a customer understands.
pub fn friendly_action(action: &str, detail: &str) -> String {
    let d = detail.trim();
    match action {
        "fix" | "repair" => format!("Ran a fix: {d}"),
        "launch" => format!("Opened a tool: {d}"),
        "cleanup" => format!("Cleaned up: {d}"),
        "script" => format!("Ran a maintenance script: {d}"),
        "memory-diagnostic" => "Started a memory test".to_string(),
        other if d.is_empty() => other.to_string(),
        other => format!("{other}: {d}"),
    }
}

/// Entries worth telling the customer about: made in the last `window` seconds and not a
/// refusal, and made on this `machine` (an audit log on a stick or share holds every PC's entries).
pub fn relevant_actions<'a>(entries: &'a [Entry], now: u64, window: u64, machine: &str) -> Vec<&'a Entry> {
    let mut v: Vec<&Entry> = entries
        .iter()
        .filter(|e| {
            e.unix + window >= now
                && e.machine.eq_ignore_ascii_case(machine)
                && matches!(e.action.as_str(), "fix" | "repair" | "cleanup" | "script" | "memory-diagnostic" | "launch")
                && !e.result.to_lowercase().starts_with("refused")
                && !e.result.to_lowercase().starts_with("failed")
        })
        .collect();
    v.sort_by_key(|e| e.unix);
    v
}

pub fn build(report: &HealthReport, actions: &[&Entry], notes: &[Note], technical: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("Computer check-up: {}\n", report.hostname));
    s.push_str(&format!(
        "Date: {}\n\n",
        timefmt::display(report.generated_unix)
    ));
    s.push_str(&format!("{}\n\n", overall_sentence(report.overall)));

    s.push_str("WHAT WE CHECKED\n");
    for sec in &report.sections {
        s.push_str(&format!("  {:<16} {}\n", sec.title, word(sec.status)));
    }

    let attention = report.attention();
    s.push_str("\nWHAT WE FOUND\n");
    if attention.is_empty() {
        s.push_str("  Nothing that needs attention.\n");
    } else {
        for (sec, item) in &attention {
            s.push_str(&format!(
                "  - {} ({}): {}\n",
                item.name, sec.title, item.detail
            ));
        }
    }

    s.push_str("\nWHAT WE DID\n");
    if actions.is_empty() {
        s.push_str("  No changes were made to your computer.\n");
    } else {
        for e in actions {
            s.push_str(&format!("  - {}\n", friendly_action(&e.action, &e.detail)));
        }
    }

    if !notes.is_empty() {
        s.push_str("\nNOTES FROM THE TECHNICIAN\n");
        for n in notes {
            s.push_str(&format!("  - {}\n", n.text));
        }
    }

    s.push_str("\nWHAT WE RECOMMEND\n");
    let soon: Vec<_> = attention
        .iter()
        .filter(|(_, i)| i.status == Health::Bad)
        .collect();
    let later: Vec<_> = attention
        .iter()
        .filter(|(_, i)| i.status == Health::Warning)
        .collect();
    if soon.is_empty() && later.is_empty() {
        s.push_str("  Nothing for now. Keep Windows and your programs up to date and keep a backup of your files.\n");
    }
    for (_, i) in &soon {
        s.push_str(&format!("  - Soon: {}\n", i.name));
    }
    for (_, i) in &later {
        s.push_str(&format!("  - When convenient: {}\n", i.name));
    }

    s.push_str("\n----------------------------------------\nTECHNICAL DETAILS\n\n");
    s.push_str(technical);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::healthreport::{finish, HealthItem, HealthSection};

    fn entry(unix: u64, action: &str, detail: &str, result: &str) -> Entry {
        Entry {
            seq: 1,
            unix,
            time: String::new(),
            user: "u".into(),
            machine: "m".into(),
            elevated: false,
            action: action.into(),
            detail: detail.into(),
            result: result.into(),
            prev: String::new(),
            hash: String::new(),
        }
    }

    fn report(statuses: &[(&str, Health, &str)]) -> HealthReport {
        let sections = statuses
            .iter()
            .map(|(title, st, detail)| HealthSection {
                id: title.to_lowercase(),
                title: title.to_string(),
                status: *st,
                summary: String::new(),
                items: if *st == Health::Good {
                    vec![]
                } else {
                    vec![HealthItem {
                        name: format!("{title} item"),
                        status: *st,
                        detail: detail.to_string(),
                    }]
                },
            })
            .collect();
        finish("PC-1".into(), 1_796_200_000, sections)
    }

    #[test]
    fn good_pc_reads_well_and_says_nothing_was_changed() {
        let r = report(&[
            ("Storage", Health::Good, ""),
            ("Security", Health::Good, ""),
        ]);
        let t = build(&r, &[], &[], "details");
        assert!(t.contains("in good health"));
        assert!(t.contains("No changes were made"));
        assert!(t.contains("Nothing that needs attention"));
        assert!(t.contains("TECHNICAL DETAILS\n\ndetails"));
    }

    #[test]
    fn problems_and_actions_are_listed_in_plain_words() {
        let r = report(&[
            ("Storage", Health::Bad, "C: has 2% free"),
            ("Security", Health::Warning, "firewall off"),
        ]);
        let e = entry(1_796_200_100, "cleanup", "User temp files, 2 GB", "done");
        let notes = vec![Note {
            unix: 1,
            time: String::new(),
            text: "Fan was clogged".into(),
        }];
        let t = build(&r, &[&e], &notes, "x");
        assert!(t.contains("problems that should be fixed soon"));
        assert!(t.contains("Cleaned up: User temp files, 2 GB"));
        assert!(t.contains("Fan was clogged"));
        assert!(t.contains("Soon: Storage item"));
        assert!(t.contains("When convenient: Security item"));
        assert!(t.find("Soon:").unwrap() < t.find("When convenient:").unwrap());
    }

    #[test]
    fn only_recent_real_actions_are_included() {
        let now = 1_796_300_000;
        let entries = vec![
            entry(now - 100, "repair", "flush-dns", "ok"),
            entry(now - 200, "blocked", "x", "refused: read-only mode"),
            entry(now - 300, "note", "hello", "saved"),
            entry(now - 400, "repair", "sfc", "failed: exit 1"),
            entry(now - 200_000, "repair", "old", "ok"),
        ];
        let v = relevant_actions(&entries, now, 86_400, "M");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].detail, "flush-dns");
    }

    #[test]
    fn actions_on_other_pcs_are_left_out() {
        let now = 1_796_300_000;
        let mut other = entry(now - 100, "repair", "fixed-pc-a", "ok");
        other.machine = "PC-A".into();
        let mut mine = entry(now - 50, "repair", "fixed-pc-b", "ok");
        mine.machine = "pc-b".into();
        let entries = vec![other, mine];
        let v = relevant_actions(&entries, now, 86_400, "PC-B");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].detail, "fixed-pc-b");
    }

    #[test]
    fn friendly_wording() {
        assert_eq!(
            friendly_action("memory-diagnostic", ""),
            "Started a memory test"
        );
        assert_eq!(friendly_action("custom", ""), "custom");
        assert_eq!(friendly_action("custom", "thing"), "custom: thing");
    }
}
