// Polyphase low-pass filters, built at engine creation, never on the render path.
// One set of coefficients serves both channels and all four decks.
use std::sync::OnceLock;

const TAPS: usize = 24;
const CENTER: usize = TAPS / 2 - 1;
const PHASES: usize = 128;
const BANDS: usize = 32;
type Kernel = [f32; TAPS];
static TABLE: OnceLock<Vec<Kernel>> = OnceLock::new();

pub(super) fn prepare() {
    TABLE.get_or_init(|| {
        let mut table = Vec::with_capacity(BANDS * PHASES);
        for band in 0..BANDS {
            let cutoff = 0.94 * 2f64.powf(-(band as f64 + 1.) / 8.);
            for phase in 0..PHASES {
                let mut taps: Kernel = std::array::from_fn(|i| {
                    let x = i as f64 - CENTER as f64 - phase as f64 / PHASES as f64;
                    let a = std::f64::consts::PI * x;
                    let sinc = if x == 0. {
                        cutoff
                    } else {
                        (a * cutoff).sin() / a
                    };
                    let window = 0.5 + 0.5 * (a / (TAPS as f64 * 0.5)).cos();
                    (sinc * window) as f32
                });
                let sum = taps.iter().sum::<f32>();
                for t in &mut taps {
                    *t /= sum;
                }
                table.push(taps);
            }
        }
        table
    });
}

pub(super) fn band(step: f64) -> usize {
    if step <= 1.000001 {
        return 0;
    }
    ((step.log2() * 8.).ceil() as usize).clamp(1, BANDS)
}

pub(super) fn sample(samples: &[[f32; 2]], at: f64, band: usize) -> [f32; 2] {
    let at = at.clamp(0., (samples.len() - 1) as f64);
    if band == 0 {
        return super::super::render::read(samples, at);
    }
    let Some(table) = TABLE.get() else {
        return super::super::render::read(samples, at);
    };
    let index = at as usize;
    let phase = ((at - index as f64) * PHASES as f64) as usize;
    let taps = &table[(band - 1) * PHASES + phase];
    let mut result = [0.; 2];
    if index >= CENTER && index - CENTER + TAPS <= samples.len() {
        for (&tap, frame) in taps.iter().zip(&samples[index - CENTER..]) {
            result[0] += frame[0] * tap;
            result[1] += frame[1] * tap;
        }
    } else {
        for (i, tap) in taps.iter().enumerate() {
            let frame = samples[(index + i).saturating_sub(CENTER).min(samples.len() - 1)];
            result[0] += frame[0] * tap;
            result[1] += frame[1] * tap;
        }
    }
    result
}
