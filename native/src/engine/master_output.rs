use super::monitor::Ramp;

const RESERVE_3_DB: f32 = 0.707_945_76;
const RELEASE_SECONDS: f64 = 0.050;

/// Linked sample-peak limiter following prototype/master-output-kernel.js.
/// Gain continues across render calls. Only the meter window resets per block.
pub(crate) struct MasterOutput {
    reserve: Ramp<1>,
    gain: f64,
    pub(crate) output_peak: f32,
    pub(crate) reduction_db: f32,
}

impl Default for MasterOutput {
    fn default() -> Self {
        Self {
            reserve: Default::default(),
            gain: 1.,
            output_peak: 0.,
            reduction_db: 0.,
        }
    }
}

impl MasterOutput {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn clear_meters(&mut self) {
        self.output_peak = 0.;
        self.reduction_db = 0.;
    }

    /// Return the peak ahead of both reserve and limiting for the existing overload warning.
    pub(super) fn process(&mut self, frames: &mut [[f32; 2]], rate: u32, reserve: bool) -> f32 {
        self.clear_meters();
        self.reserve
            .target([if reserve { RESERVE_3_DB } else { 1. }], rate);
        let release = (-1. / (RELEASE_SECONDS * f64::from(rate))).exp();
        let mut input_peak = 0_f32;
        let mut min_gain = 1_f64;
        for frame in frames {
            let [l, r] = frame.map(|v| if v.is_finite() { v } else { 0. });
            let peak = l.abs().max(r.abs());
            input_peak = input_peak.max(peak);
            let scale = f64::from(self.reserve.next()[0]);
            let target = (f64::from(peak) * scale).max(1.).recip();
            self.gain = target.min(1. - (1. - self.gain) * release);
            let multiplier = scale * self.gain;
            *frame = [l, r].map(|v| (f64::from(v) * multiplier) as f32);
            self.output_peak = self.output_peak.max(frame[0].abs().max(frame[1].abs()));
            // The envelope continues recovering in silence. No signal is being attenuated.
            if peak > 0. {
                min_gain = min_gain.min(self.gain);
            }
        }
        if min_gain < 1. {
            self.reduction_db = (-20. * min_gain.log10()) as f32;
        }
        input_peak
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_stereo_overload_and_release_across_blocks() {
        // Original JS kernel, 8 kHz, one overload followed by 50 ms below threshold.
        let mut master = MasterOutput::default();
        let mut hit = [[2., -0.5]];
        assert_eq!(master.process(&mut hit, 8000, true), 2.);
        assert_eq!(hit[0], [1., -0.25]);
        assert_eq!(master.output_peak, 1.);
        assert!((master.reduction_db - 3.020_6).abs() < 1e-5);
        let mut tail = [[0.25, -0.25]; 400];
        master.process(&mut tail, 8000, true);
        assert!((tail[0][0] - 0.125_129_8).abs() < 1e-6);
        assert!((tail[399][1] + 0.157_861_7).abs() < 1e-6);
        assert!((master.reduction_db - 3.011_585).abs() < 1e-5);
        let mut invalid = [[f32::NAN, 0.25]];
        master.process(&mut invalid, 8000, true);
        assert_eq!(invalid[0][0], 0.);
        assert!((invalid[0][1] - 0.157_909_45).abs() < 1e-6);
        master.process(&mut [[0.; 2]], 8000, true);
        assert_eq!((master.output_peak, master.reduction_db), (0., 0.));
    }

    #[test]
    fn default_unity_and_smooth_reserve_change() {
        let mut master = MasterOutput::default();
        let mut frame = [[0.25, -1.]];
        master.process(&mut frame, 48000, false);
        assert_eq!(frame[0], [0.25, -1.]);
        let mut ramp = [frame[0]; 480];
        master.process(&mut ramp, 48000, true);
        assert!(ramp[0][1] < -0.999);
        assert!(ramp.windows(2).all(|w| w[0][1] < w[1][1]));
        assert_eq!(ramp[479][1], -RESERVE_3_DB);
        assert_eq!(master.reduction_db, 0.);
        let mut right = [[-0.5, 4.]];
        master.process(&mut right, 48000, true);
        assert_eq!(right[0], [-0.125, 1.]);
        master.reset();
        master.process(&mut frame, 48000, false);
        assert_eq!(frame[0], [0.25, -1.]);
    }
}
