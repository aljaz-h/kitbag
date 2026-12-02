use rand::seq::SliceRandom;
use rand::{rngs::OsRng, Rng};

const LOWER: &[u8] = b"abcdefghijkmnopqrstuvwxyz"; // no 'l'
const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ"; // no I, O
const DIGITS: &[u8] = b"23456789"; // no 0, 1
const SYMBOLS: &[u8] = b"!@#$%^&*-_=+?";

/// Generate a password using the OS CSPRNG. Guarantees at least one char
/// from each enabled class. Ambiguous characters (0/O, 1/l/I) are excluded.
pub fn generate(length: usize, symbols: bool) -> Result<String, String> {
    if !(8..=128).contains(&length) {
        return Err("length must be between 8 and 128".into());
    }
    let mut classes: Vec<&[u8]> = vec![LOWER, UPPER, DIGITS];
    if symbols {
        classes.push(SYMBOLS);
    }
    let all: Vec<u8> = classes.iter().flat_map(|c| c.iter().copied()).collect();
    let mut rng = OsRng;
    let mut out: Vec<u8> = classes.iter().map(|c| c[rng.gen_range(0..c.len())]).collect();
    while out.len() < length {
        out.push(all[rng.gen_range(0..all.len())]);
    }
    out.shuffle(&mut rng);
    Ok(String::from_utf8(out).expect("ascii"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_all_classes() {
        for _ in 0..200 {
            let p = generate(12, true).unwrap();
            assert_eq!(p.len(), 12);
            assert!(p.bytes().any(|b| LOWER.contains(&b)));
            assert!(p.bytes().any(|b| UPPER.contains(&b)));
            assert!(p.bytes().any(|b| DIGITS.contains(&b)));
            assert!(p.bytes().any(|b| SYMBOLS.contains(&b)));
        }
    }

    #[test]
    fn no_symbols_and_bounds() {
        let p = generate(20, false).unwrap();
        assert!(!p.bytes().any(|b| SYMBOLS.contains(&b)));
        assert!(generate(4, true).is_err());
        assert!(generate(500, true).is_err());
    }
}
