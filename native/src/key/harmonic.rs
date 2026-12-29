// Normalize named keys, Camelot and Open Key into the same chromatic scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pc: i8,
    minor: bool,
}

impl Key {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.starts_with(|c: char| c.is_ascii_digit()) {
            let suffix = text.chars().next_back()?;
            let number = text.strip_suffix(suffix)?;
            if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n = number.parse::<i8>().ok().filter(|n| (1..=12).contains(n))?;
            // C major and A minor are cell 8 in Camelot and cell 1 in Open Key.
            let (origin, minor) = match suffix.to_ascii_lowercase() {
                'a' => (8, true),
                'b' => (8, false),
                'm' => (1, true),
                'd' => (1, false),
                _ => return None,
            };
            return Some(Self {
                pc: ((n - origin) * 7 - if minor { 3 } else { 0 }).rem_euclid(12),
                minor,
            });
        }
        let mut notes = text.chars();
        let pc: i8 = match notes.next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' => 11,
            _ => return None,
        };
        let mut suffix = notes.as_str();
        let accidental = match notes.next() {
            Some('#' | '♯') => {
                suffix = notes.as_str();
                1
            }
            Some('b' | '♭') => {
                suffix = notes.as_str();
                -1
            }
            _ => 0,
        };
        let minor = match suffix.trim_start() {
            "" | "maj" | "major" => false,
            "m" | "min" | "minor" => true,
            _ => return None,
        };
        Some(Self {
            pc: (pc + accidental).rem_euclid(12),
            minor,
        })
    }

    pub fn transpose(self, semitones: i8) -> Self {
        Self {
            pc: (self.pc + semitones.rem_euclid(12)) % 12,
            ..self
        }
    }

    pub fn compatible(self, other: Self) -> bool {
        // Relative major/minor share a wheel cell. Adjacent cells are a fifth apart.
        let major = |k: Self| k.pc + if k.minor { 3 } else { 0 };
        let delta = (major(self) - major(other)).rem_euclid(12);
        delta == 0 || (self.minor == other.minor && matches!(delta, 5 | 7))
    }
}

pub(crate) fn shifted(key: &str, shift: i8) -> Option<String> {
    let k = Key::parse(key)?.transpose(shift);
    let name = match k.pc {
        3 => "Eb",
        8 => "Ab",
        10 => "Bb",
        _ => super::NOTES[k.pc as usize],
    };
    Some(format!("{name}{}", if k.minor { "m" } else { "" }))
}

#[cfg(test)]
#[test]
fn harmonic_key_notation_and_neighbors() {
    let key = |name| Key::parse(name).unwrap();
    assert_eq!(key("1m"), key("8A"));
    assert_eq!(key("1d"), key("C major"));
    assert_eq!(key("12B"), key("E"));
    assert_eq!(key("G♯ minor"), key("A♭m"));
    assert!(key("12A").compatible(key("1A")));
    assert!(key("C").compatible(key("Am")));
    assert!(!key("C").compatible(key("Em")));
    assert_eq!(shifted("Bm", 4).as_deref(), Some("Ebm"));
    for name in ["13A", "01B", "A#?", "Unknown", "", "1♭"] {
        assert!(Key::parse(name).is_none());
    }
}
