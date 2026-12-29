use std::sync::OnceLock;

use rtx_prim::F;

use crate::WAVELENGTH_COUNT;
use crate::Wavelength;

/// Shortest wavelength considered, in nanometers.
const START: f64 = 380.;

/// Longest wavelength considered, in nanometers.
const END: f64 = 780.;

/// Number of slices the range is divided into to build the table.
const STEPS: usize = 4000;

/// Relative power of D65 daylight, every 10 nanometers from `START` to `END`.
const D65: [f64; 41] = [
    49.9755, 54.6482, 82.7549, 91.486, 93.4318, 86.6823, 104.865, 117.008, 117.812, 114.861,
    115.923, 108.811, 109.354, 107.802, 104.79, 107.689, 104.405, 104.046, 100., 96.3342, 95.788,
    88.6856, 90.0062, 89.5991, 87.6987, 83.2886, 83.6992, 80.0268, 80.2146, 82.2778, 78.2842,
    69.7213, 71.6091, 74.349, 61.604, 69.8856, 75.087, 63.5927, 46.4182, 66.8054, 63.3828,
];

/// Matrix from CIE XYZ to linear sRGB.
const XYZ_TO_RGB: [[f64; 3]; 3] = [
    [3.2404542, -1.5371385, -0.4985314],
    [-0.969266, 1.8760108, 0.041556],
    [0.0556434, -0.2040259, 1.0572252],
];

/// The table of wavelengths that paths pick from, shortest first and built on first
/// use.
///
/// Wavelengths the eye responds to more under daylight are closer together, so picking
/// an entry uniformly favors them. The RGB of the entries averages to exactly white.
pub fn wavelengths() -> &'static [Wavelength] {
    static TABLE: OnceLock<Vec<Wavelength>> = OnceLock::new();

    TABLE.get_or_init(build)
}

/// Pick `WAVELENGTH_COUNT` wavelengths with a density proportional to the size of their
/// response, each weighted by the response over that density.
fn build() -> Vec<Wavelength> {
    let width = (END - START) / STEPS as f64;
    let nanometers = |i: usize| START + (i as f64 + 0.5) * width;

    let responses: Vec<[f64; 3]> = (0..STEPS).map(|i| response(nanometers(i))).collect();
    let density: Vec<f64> = responses
        .iter()
        .map(|rgb| rgb.iter().map(|c| c.abs()).sum())
        .collect();
    let total: f64 = density.iter().sum();

    let mut picked = Vec::with_capacity(WAVELENGTH_COUNT);
    let mut step = 0;
    let mut below = 0.;

    for i in 0..WAVELENGTH_COUNT {
        let target = (i as f64 + 0.5) / WAVELENGTH_COUNT as f64 * total;
        while below + density[step] < target {
            below += density[step];
            step += 1;
        }

        let within = (target - below) / density[step] - 0.5;
        let weight = responses[step].map(|c| c / density[step]);
        picked.push((nanometers(step) + within * width, weight));
    }

    let mean =
        [0, 1, 2].map(|c| picked.iter().map(|(_, w)| w[c]).sum::<f64>() / WAVELENGTH_COUNT as f64);

    picked
        .into_iter()
        .map(|(nanometers, weight)| Wavelength {
            rgb: [0, 1, 2].map(|c| (weight[c] / mean[c]) as F),
            micrometers: (nanometers / 1000.) as F,
        })
        .collect()
}

/// The linear RGB that a wavelength of daylight contributes, up to a constant factor.
/// Channels can be negative, since a pure wavelength is outside what RGB can show.
fn response(nanometers: f64) -> [f64; 3] {
    let xyz = observer(nanometers);
    let light = daylight(nanometers);

    XYZ_TO_RGB.map(|row| light * row.iter().zip(xyz).map(|(m, c)| m * c).sum::<f64>())
}

/// The power of daylight at a wavelength, interpolated from `D65`.
fn daylight(nanometers: f64) -> f64 {
    let at = (nanometers - START) / 10.;
    let i = (at as usize).min(D65.len() - 2);

    D65[i] + (D65[i + 1] - D65[i]) * (at - i as f64)
}

/// The CIE 1931 XYZ response of the eye to a wavelength, as a sum of Gaussian lobes.
///
/// See "Simple Analytic Approximations to the CIE XYZ Color Matching Functions" by Wyman,
/// Sloan and Shirley.
fn observer(nanometers: f64) -> [f64; 3] {
    let lobe = |center: f64, below: f64, above: f64| {
        let width = if nanometers < center { below } else { above };
        (-0.5 * ((nanometers - center) / width).powi(2)).exp()
    };

    [
        1.056 * lobe(599.8, 37.9, 31.) + 0.362 * lobe(442., 16., 26.7)
            - 0.065 * lobe(501.1, 20.4, 26.2),
        0.821 * lobe(568.8, 46.9, 40.5) + 0.286 * lobe(530.9, 16.3, 31.1),
        1.217 * lobe(437., 11.8, 36.) + 0.681 * lobe(459., 26., 13.8),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_is_close_to_the_white_of_srgb() {
        let sum = (0..STEPS)
            .map(|i| response(START + (i as f64 + 0.5) * (END - START) / STEPS as f64))
            .fold([0.; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);

        for c in sum {
            assert!((c / sum[1] - 1.).abs() < 0.02, "{sum:?}");
        }
    }

    #[test]
    fn the_table_covers_visible_light_and_averages_to_white() {
        let table = wavelengths();

        assert_eq!(table.len(), WAVELENGTH_COUNT);
        assert!(table.is_sorted_by_key(|w| w.micrometers));
        assert!(table[0].micrometers < 0.41 && table[WAVELENGTH_COUNT - 1].micrometers > 0.66);

        for c in 0..3 {
            let mean = table.iter().map(|w| w.rgb[c]).sum::<F>() / WAVELENGTH_COUNT as F;
            assert!((mean - 1.).abs() < 1e-4);
        }
    }

    #[test]
    fn red_green_and_blue_are_where_they_should_be() {
        let brightest = |c: usize| {
            wavelengths()
                .iter()
                .max_by(|a, b| a.rgb[c].total_cmp(&b.rgb[c]))
                .unwrap()
                .micrometers
        };

        assert!(brightest(0) > 0.59);
        assert!((0.50..0.57).contains(&brightest(1)));
        assert!(brightest(2) < 0.48);
    }
}
