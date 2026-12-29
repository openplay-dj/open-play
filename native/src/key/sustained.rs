use super::Magnitudes;

/// A median across three adjacent windows estimates sustained energy.
/// Compare against the unfiltered centre's nine-bin median (about 17–31 Hz).
/// The four edge bins on either side lie outside the pitch analysis band.
pub(super) fn separate(before: &Magnitudes, center: &Magnitudes, after: &Magnitudes) -> Magnitudes {
    let mut out = [0.; super::N / 2];
    let mut total = 0.;
    let mut ridges = 0.;
    for (i, bins) in center.windows(9).enumerate() {
        let k = i + 4;
        let sustained = before[k]
            .min(after[k])
            .max(center[k].min(before[k].max(after[k])));
        let mut neighbors = [0.; 9];
        neighbors.copy_from_slice(bins);
        let broadband = *neighbors.select_nth_unstable_by(4, f64::total_cmp).1;
        let power = sustained * sustained;
        total += power;
        if sustained > 3. * broadband {
            ridges += power;
        }
        // Give transient content a 2:1 margin. The squared soft mask
        // attenuates the background without manufacturing zero bins.
        let mask = power / (power + 4. * broadband * broadband + 1e-24);
        out[k] = sustained * mask * mask;
    }
    // Reject diffuse windows before testing flatness on their masked spectra.
    if ridges < total * 0.2 {
        out.fill(0.);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::*;
    #[test]
    fn tonal_bed_over_broadband_attacks() {
        let mut seed = 123u32;
        let mut bed = Vec::new();
        let mut drums = Vec::new();
        for i in 0..80000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let scale = if i % 2000 < 550 { 0.6 } else { 0.12 };
            let noise = scale * seed as i32 as f32 / i32::MAX as f32;
            drums.push([noise; 2]);
            let time = TAU * i as f64 / 8000.;
            let chord = [261.626, 329.628, 391.995]
                .iter()
                .map(|hz| (time * hz).sin())
                .sum::<f64>() as f32;
            bed.push([noise + 0.12 * chord; 2]);
        }
        assert!(estimate(&drums, 8000).is_err());
        assert_eq!(estimate(&bed, 8000).unwrap(), "C");
    }
}
