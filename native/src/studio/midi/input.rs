use midir::{MidiInput, MidiInputConnection};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Mapping {
    #[default]
    Hercules,
    PitchBend,
}

impl Mapping {
    pub fn decks(self) -> usize {
        match self {
            Self::Hercules => 2,
            Self::PitchBend => 4,
        }
    }
}

pub(super) enum Action {
    Position(f64, bool),
    Sync,
    Off,
}

type Packet = (Instant, [u8; 3]);
pub(super) const CAPACITY: usize = 256;
pub(super) struct Sender {
    mapping: Mapping,
    queue: rtrb::Producer<Packet>,
    overflow: Arc<AtomicBool>,
}

impl Sender {
    pub(super) fn send(&mut self, data: &[u8]) -> bool {
        let &[status, n @ 0..=127, value @ 0..=127] = data else {
            return false;
        };
        let wanted = match self.mapping {
            Mapping::PitchBend => matches!(status, 0xe0..=0xe3),
            Mapping::Hercules => matches!(
                (status, n),
                (0xb1 | 0xb2 | 0xb4 | 0xb5, 8 | 40) | (0x91 | 0x92 | 0x94 | 0x95, 5)
            ),
        };
        if !wanted {
            return false;
        }
        if self
            .queue
            .push((Instant::now(), [status, n, value]))
            .is_err()
        {
            self.overflow.store(true, Ordering::Release);
        }
        true
    }
}

pub struct Input {
    _connection: Option<MidiInputConnection<()>>,
    pub name: String,
    pub mapping: Mapping,
    queue: rtrb::Consumer<Packet>,
    overflow: Arc<AtomicBool>,
    // MSB and LSB must belong to the same input, channel and deck generation.
    halves: [[Option<(Instant, u8)>; 2]; 4],
    pub(super) since: [Instant; 4],
}

fn client() -> Result<MidiInput, String> {
    MidiInput::new("Open Play tempo").map_err(|e| e.to_string())
}

pub fn sources() -> Result<Vec<(String, String)>, String> {
    let c = client()?;
    Ok(c.ports()
        .into_iter()
        .filter_map(|p| Some((p.id(), c.port_name(&p).ok()?)))
        .collect())
}

impl Input {
    pub(super) fn channel(name: String, mapping: Mapping) -> (Self, Sender) {
        let (tx, queue) = rtrb::RingBuffer::new(CAPACITY);
        let overflow = Arc::new(AtomicBool::new(false));
        (
            Self {
                _connection: None,
                name,
                mapping,
                queue,
                overflow: overflow.clone(),
                halves: Default::default(),
                since: [Instant::now(); 4],
            },
            Sender {
                mapping,
                queue: tx,
                overflow,
            },
        )
    }

    pub fn connect(
        id: &str,
        name: &str,
        mapping: Mapping,
        ctx: eframe::egui::Context,
    ) -> Result<Self, String> {
        let c = client()?;
        let port = c
            .find_port_by_id(id)
            .filter(|p| c.port_name(p).is_ok_and(|s| s == name))
            .ok_or("Input changed. Refresh the list and choose again.")?;
        let (mut input, mut sender) = Self::channel(name.to_owned(), mapping);
        input._connection = Some(
            c.connect(
                &port,
                "Tempo",
                move |_, data, _| {
                    if sender.send(data) {
                        ctx.request_repaint();
                    }
                },
                (),
            )
            .map_err(|e| e.to_string())?,
        );
        Ok(input)
    }

    pub(super) fn next(&mut self) -> Result<Option<(usize, Action)>, &'static str> {
        while let Ok((when, [status, n, v])) = self.queue.pop() {
            if self.overflow.load(Ordering::Acquire) || when.elapsed() > Duration::from_millis(500)
            {
                return Err("MIDI tempo disconnected after input delay. Reconnect to resume.");
            }
            let ch = usize::from(status & 15);
            let d = match self.mapping {
                Mapping::PitchBend if status >> 4 == 14 => ch,
                Mapping::Hercules if status >> 4 != 14 => (ch - 1) % 3,
                _ => continue,
            };
            if when <= self.since[d] {
                continue;
            }
            let action = match status >> 4 {
                9 if v > 0 => {
                    if ch >= 4 {
                        Action::Off
                    } else {
                        Action::Sync
                    }
                }
                14 => Action::Position(bipolar(v, n), false),
                11 => {
                    let pair = &mut self.halves[d + 2 * usize::from(ch >= 4)];
                    let side = usize::from(n == 40);
                    pair[side] = Some((when, v));
                    let [Some((hi, a)), Some((lo, b))] = *pair else {
                        continue;
                    };
                    if hi.min(lo) <= self.since[d]
                        || when.duration_since(hi.min(lo)) > Duration::from_millis(50)
                    {
                        pair[1 - side] = None;
                        continue;
                    }
                    *pair = [None; 2];
                    Action::Position(-bipolar(a, b), ch >= 4)
                }
                _ => continue,
            };
            return Ok(Some((d, action)));
        }
        Ok(None)
    }
}

fn bipolar(msb: u8, lsb: u8) -> f64 {
    let value = f64::from(msb) * 128. + f64::from(lsb) - 8192.;
    value / if value < 0. { 8192. } else { 8191. }
}
