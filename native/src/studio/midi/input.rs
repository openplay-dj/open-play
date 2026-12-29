use super::preset::{Action, BackwardNote, BrowseAction, Mapping, extra_cc, note};
use midir::{MidiInput, MidiInputConnection};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

type Packet = (Instant, [u8; 3]);
pub(super) const CAPACITY: usize = 256;
pub(super) struct Sender {
    mapping: Mapping,
    backward: Option<BackwardNote>,
    queue: rtrb::Producer<Packet>,
    overflow: Arc<AtomicBool>,
}

impl Sender {
    pub(super) fn send(&mut self, data: &[u8]) -> bool {
        let &[status, n @ 0..=127, value @ 0..=127] = data else {
            return false;
        };
        let when = Instant::now();
        let ch = status & 15;
        let wanted = match self.mapping {
            Mapping::PitchBend => matches!(status, 0xe0..=0xe3),
            _ => match status >> 4 {
                8 | 9 => {
                    self.backward.is_some_and(|key| key.matches(ch, n))
                        || note(self.mapping, ch, n, when).is_some()
                }
                11 => {
                    matches!((ch, n), (1 | 2 | 4 | 5, 8 | 40))
                        || self.mapping == Mapping::HerculesMixer
                            && extra_cc(ch, n, value, when).is_some()
                }
                _ => false,
            },
        };
        if !wanted {
            return false;
        }
        if self.queue.push((when, [status, n, value])).is_err() {
            self.overflow.store(true, Ordering::Release);
        }
        true
    }
}

pub struct Input {
    _connection: Option<MidiInputConnection<()>>,
    pub name: String,
    pub mapping: Mapping,
    pub backward: Option<BackwardNote>,
    backward_held: bool,
    queue: rtrb::Consumer<Packet>,
    overflow: Arc<AtomicBool>,
    // MSB and LSB must belong to the same input, channel and deck generation.
    halves: [[Option<(Instant, u8)>; 2]; 4],
    pressed: [[Option<Instant>; 14]; 6],
    pads: [[Option<Instant>; 128]; 2],
    pub(super) since: [Instant; 4],
}

fn client() -> Result<MidiInput, String> {
    MidiInput::new("Open Play controls").map_err(|e| e.to_string())
}

pub fn sources() -> Result<Vec<(String, String)>, String> {
    let c = client()?;
    Ok(c.ports()
        .into_iter()
        .filter_map(|p| Some((p.id(), c.port_name(&p).ok()?)))
        .collect())
}

impl Input {
    pub(super) fn channel(
        name: String,
        mapping: Mapping,
        backward: Option<BackwardNote>,
    ) -> (Self, Sender) {
        let backward = backward.filter(|_| mapping == Mapping::HerculesMixer);
        let (tx, queue) = rtrb::RingBuffer::new(CAPACITY);
        let overflow = Arc::new(AtomicBool::new(false));
        (
            Self {
                _connection: None,
                name,
                mapping,
                backward,
                backward_held: false,
                queue,
                overflow: overflow.clone(),
                halves: Default::default(),
                pressed: Default::default(),
                pads: [[None; 128]; 2],
                since: [Instant::now(); 4],
            },
            Sender {
                mapping,
                backward,
                queue: tx,
                overflow,
            },
        )
    }

    pub fn connect(
        id: &str,
        name: &str,
        mapping: Mapping,
        backward: Option<BackwardNote>,
        ctx: eframe::egui::Context,
    ) -> Result<Self, String> {
        let c = client()?;
        let port = c
            .find_port_by_id(id)
            .filter(|p| c.port_name(p).is_ok_and(|s| s == name))
            .ok_or("Input changed. Refresh the list and choose again.")?;
        let (mut input, mut sender) = Self::channel(name.to_owned(), mapping, backward);
        input._connection = Some(
            c.connect(
                &port,
                "Controls",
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

    // Retire the gesture without releasing the physical key. A late surface
    // tick must not become a bend or a seek on the next transport.
    pub(super) fn retire_touch(&mut self, deck: usize) {
        if deck < 2 {
            for ch in [deck + 1, deck + 4] {
                if self.pressed[ch][8].is_some() {
                    self.pressed[ch][8] = Some(self.since[deck]);
                }
            }
        }
    }

    fn retired_touch(&self, deck: usize) -> bool {
        [deck + 1, deck + 4]
            .into_iter()
            .any(|ch| self.pressed[ch][8].is_some_and(|start| start <= self.since[deck]))
    }

    pub(super) fn next(&mut self) -> Result<Option<(usize, Action)>, &'static str> {
        while let Ok((when, [status, n, v])) = self.queue.pop() {
            if self.overflow.load(Ordering::Acquire) || when.elapsed() > Duration::from_millis(500)
            {
                return Err("MIDI disconnected after input delay. Reconnect to resume.");
            }
            let ch = status & 15;
            // The assigned button is global even on a deck channel and can
            // use notes outside the preset's fixed-size button banks.
            if matches!(status >> 4, 8 | 9) && self.backward.is_some_and(|key| key.matches(ch, n)) {
                let down = status >> 4 == 9 && v != 0;
                let held = std::mem::replace(&mut self.backward_held, down);
                if down && !held {
                    return Ok(Some((0, Action::Browse(BrowseAction::Backward))));
                }
                continue;
            }
            // Only validated packets from Sender enter this queue. Global
            // controls on channels 1 and 4 have no deck generation.
            let (d, since) = match (self.mapping, ch) {
                (Mapping::PitchBend, _) => (usize::from(ch), Some(self.since[usize::from(ch)])),
                (_, 1 | 4 | 6) => (0, Some(self.since[0])),
                (_, 2 | 5 | 7) => (1, Some(self.since[1])),
                _ => (0, None),
            };
            let stale = |t| since.is_some_and(|epoch| t <= epoch);
            let action = match status >> 4 {
                8 | 9 => {
                    let Some(action) = note(self.mapping, ch, n, when) else {
                        continue;
                    };
                    let down = status >> 4 == 9 && v != 0;
                    if down && let Action::Touch { fast, .. } = action {
                        // Only the bank that began the gesture may release it.
                        let other = if fast { d + 1 } else { d + 4 };
                        if self.pressed[other][8].is_some() {
                            continue;
                        }
                    }
                    // A Stop or load invalidates actions, not the physical
                    // button. Wait for its release even if the press was stale.
                    let bank: &mut [_] = match action {
                        Action::Pad { .. } => &mut self.pads[d],
                        _ => &mut self.pressed[usize::from(ch)],
                    };
                    let Some(held) = bank.get_mut(usize::from(n)) else {
                        continue;
                    };
                    if down {
                        if held.is_some() {
                            continue;
                        }
                        *held = Some(when);
                        if stale(when) {
                            continue;
                        }
                        action
                    } else {
                        let Some(start) = held.take() else { continue };
                        if stale(start) {
                            continue;
                        }
                        match action {
                            Action::Cue(_) => Action::Cue(false),
                            Action::Pad { note, .. } => Action::Pad { note, down: false },
                            Action::Touch { fast, .. } => Action::Touch { fast, down: false },
                            _ => continue,
                        }
                    }
                }
                _ if stale(when) => continue,
                14 => Action::Position(bipolar(v, n), false),
                11 if !matches!(n, 8 | 40) => {
                    let Some(extra) = extra_cc(ch, n, v, when) else {
                        continue;
                    };
                    if matches!(extra, Action::Jog { surface: true, .. }) && self.retired_touch(d) {
                        continue;
                    }
                    extra
                }
                11 => {
                    let bank = d + 2 * usize::from(ch >= 4);
                    let pair = &mut self.halves[bank];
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
