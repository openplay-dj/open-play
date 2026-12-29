use std::time::Instant;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Mapping {
    #[default]
    Hercules,
    HerculesTransport,
    HerculesMixer,
    PitchBend,
}

impl Mapping {
    pub fn decks(self) -> usize {
        match self {
            Self::Hercules | Self::HerculesTransport | Self::HerculesMixer => 2,
            Self::PitchBend => 4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BrowseAction {
    Step(i32),
    Focus,
    Backward,
    PrepareAdd,
    PrepareOpen,
    Load(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BackwardNote {
    channel: u8,
    number: u8,
}

impl std::fmt::Display for BackwardNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "channel {} · note {}", self.channel, self.number)
    }
}

impl BackwardNote {
    pub fn parse(channel: &str, number: &str) -> Result<Self, String> {
        let (Ok(channel @ 1..=16), Ok(number @ 0..=127)) =
            (channel.trim().parse::<u8>(), number.trim().parse::<u8>())
        else {
            return Err("Enter a MIDI channel from 1 to 16 and a note from 0 to 127.".into());
        };
        if note(Mapping::HerculesMixer, channel - 1, number, Instant::now()).is_some() {
            return Err("That note already controls another action. Choose an unused note.".into());
        }
        Ok(Self { channel, number })
    }

    pub(super) fn matches(self, ch: u8, number: u8) -> bool {
        self.channel == ch + 1 && self.number == number
    }
}

pub(super) enum Action {
    Browse(BrowseAction),
    Crossfade(u8),
    Channel(u8, u8),
    Jog {
        surface: bool,
        delta: i32,
        at: Instant,
    },
    Touch {
        fast: bool,
        down: bool,
    },
    Pad {
        note: u8,
        down: bool,
    },
    Vinyl,
    Position(f64, bool),
    Sync,
    Off,
    Play,
    Cue(bool),
    HeadphoneCue,
    AutoLoopFour,
    LoopHalf,
    LoopDouble,
    LoopIn,
    LoopOut,
    TapTempo(Instant),
    Quantize,
    Slip,
    Range,
    Previous,
    Stutter,
}

// The preset uses channels 2/3 for A/B and 5/6 for their shifted controls.
// Keep the original tempo-only selection immune to transport notes.
pub(super) fn note(mapping: Mapping, ch: u8, number: u8, when: Instant) -> Option<Action> {
    use Action::*;
    if mapping == Mapping::HerculesMixer {
        match (ch, number) {
            (0, 0) => return Some(Browse(BrowseAction::Focus)),
            (0, 3) => return Some(Browse(BrowseAction::PrepareAdd)),
            (3, 3) => return Some(Browse(BrowseAction::PrepareOpen)),
            (1 | 2 | 4 | 5, 8) => {
                return Some(Touch {
                    fast: ch >= 4,
                    down: true,
                });
            }
            // Channels 7/8 keep their original bank and pad number.
            (6 | 7, 0x00..=0x17 | 0x40..=0x57 | 0x60..=0x66 | 0x70..=0x7f) => {
                return Some(Pad {
                    note: number,
                    down: true,
                });
            }
            (4 | 5, 1) => return Some(Vinyl),
            (1 | 2, 13) => return Some(Browse(BrowseAction::Load(usize::from(ch - 1)))),
            _ => {}
        }
    }
    if !matches!(ch, 1 | 2 | 4 | 5) {
        return None;
    }
    Some(match (ch >= 4, number) {
        (false, 5) => Sync,
        (true, 5) => Off,
        _ if mapping == Mapping::Hercules => return None,
        (false, 1) => Slip,
        (false, 2) => Quantize,
        (false, 3) => AutoLoopFour,
        (false, 6) => Cue(true),
        (false, 7) => Play,
        (false, 9) => LoopIn,
        (false, 10) => LoopOut,
        (false, 12) => HeadphoneCue,
        (true, 2) => Range,
        (true, 6) => Previous,
        (true, 7) => Stutter,
        (true, 9) => LoopHalf,
        (true, 10) => LoopDouble,
        (true, 12) => TapTempo(when),
        _ => return None,
    })
}

pub(super) fn extra_cc(ch: u8, n: u8, v: u8, at: Instant) -> Option<Action> {
    let relative = || {
        if v < 64 {
            i32::from(v)
        } else {
            i32::from(v) - 128
        }
    };
    match (ch, n) {
        (0, 0) => Some(Action::Crossfade(v)),
        (1 | 2, 0..=5) => Some(Action::Channel(n, v)),
        (1 | 2 | 4 | 5, 9 | 10) if v != 0 => Some(Action::Jog {
            surface: n == 10,
            delta: relative(),
            at,
        }),
        (0 | 3, 1) if v != 0 => {
            let step = relative();
            Some(Action::Browse(BrowseAction::Step(if ch == 3 {
                10 * step
            } else {
                step
            })))
        }
        _ => None,
    }
}
