use rtx_prim::Color;
use rtx_prim::F;

use crate::Curve;
use crate::curve::CENTER;
use crate::curve::HALF_WIDTH;
use crate::wavelengths;

/// The fit uses one in this many entries of the wavelength table.
const STRIDE: usize = 8;

/// Steps after which a fit settles for the best it has found.
const MAX_ITERATIONS: usize = 200;

/// Distance in RGB at which a fit is close enough to stop.
const TOLERANCE: f64 = 1e-5;

/// Closest a fitted channel gets to zero or one, which a curve only reaches with
/// infinite coefficients.
const DARKEST: f64 = 1e-5;

impl Curve {
    /// The curve that is seen as `color` under daylight. Channels are clamped to
    /// between zero and one.
    pub fn fit(color: Color) -> Self {
        let target = color
            .to_array()
            .map(|c| (c as f64).clamp(DARKEST, 1. - DARKEST));

        let gray = target.iter().sum::<f64>() / 3.;
        let start = [0., 0., (gray - 0.5) / (gray * (1. - gray)).sqrt()];

        Self::new(descend(start, target).map(|c| c as F))
    }
}

/// The coefficients of a curve seen as `target`, found with the Levenberg-Marquardt
/// algorithm starting from `at`.
fn descend(mut at: [f64; 3], target: [f64; 3]) -> [f64; 3] {
    let samples = samples();
    let mut damping = 1e-3;
    let mut best = evaluate(&samples, at, target);

    for _ in 0..MAX_ITERATIONS {
        if best.error < TOLERANCE * TOLERANCE {
            break;
        }

        let Some(step) = best.step(damping) else {
            break;
        };
        let next = [at[0] - step[0], at[1] - step[1], at[2] - step[2]];
        let attempt = evaluate(&samples, next, target);

        if attempt.error < best.error {
            at = next;
            best = attempt;
            damping = (damping * 0.3).max(1e-12);
        } else {
            damping *= 4.;
            if damping > 1e12 {
                break;
            }
        }
    }

    at
}

/// A wavelength the fit is evaluated at.
struct Sample {
    /// The wavelength as the quadratic takes it: offset by `CENTER`, over `HALF_WIDTH`.
    l: f64,

    /// The RGB it contributes. Each channel sums to one over all samples.
    rgb: [f64; 3],
}

/// An evenly spaced subset of the wavelength table.
fn samples() -> Vec<Sample> {
    let picked: Vec<_> = wavelengths()
        .iter()
        .skip(STRIDE / 2)
        .step_by(STRIDE)
        .collect();
    let sum = [0, 1, 2].map(|c| picked.iter().map(|w| w.rgb[c] as f64).sum::<f64>());

    picked
        .iter()
        .map(|w| Sample {
            l: (w.micrometers - CENTER) as f64 / HALF_WIDTH as f64,
            rgb: [0, 1, 2].map(|c| w.rgb[c] as f64 / sum[c]),
        })
        .collect()
}

/// How close a set of coefficients comes to the target color.
struct Evaluation {
    /// The color of the curve minus the target.
    residual: [f64; 3],

    /// The derivative of each channel, by row, with respect to each coefficient, by
    /// column.
    jacobian: [[f64; 3]; 3],

    /// Squared length of `residual`.
    error: f64,
}

/// Compare the color of the curve with coefficients `a`, `b` and `c` to `target`.
fn evaluate(samples: &[Sample], [a, b, c]: [f64; 3], target: [f64; 3]) -> Evaluation {
    let mut residual = target.map(|t| -t);
    let mut jacobian = [[0.; 3]; 3];

    for Sample { l, rgb } in samples {
        let x = (a * l + b) * l + c;
        let root = (1. + x * x).sqrt();
        let value = 0.5 + 0.5 * x / root;
        let slope = 0.5 / (root * root * root);

        for i in 0..3 {
            residual[i] += rgb[i] * value;
            for (j, power) in [l * l, *l, 1.].into_iter().enumerate() {
                jacobian[i][j] += rgb[i] * slope * power;
            }
        }
    }

    Evaluation {
        residual,
        jacobian,
        error: residual.iter().map(|r| r * r).sum(),
    }
}

impl Evaluation {
    /// The step to subtract from the coefficients. More damping makes it shorter and
    /// closer to gradient descent. `None` if the equations have no single solution.
    fn step(&self, damping: f64) -> Option<[f64; 3]> {
        let j = &self.jacobian;
        let mut normal = [[0.; 3]; 3];
        let mut gradient = [0.; 3];

        for r in 0..3 {
            for c in 0..3 {
                normal[r][c] = (0..3).map(|i| j[i][r] * j[i][c]).sum();
            }
            normal[r][r] *= 1. + damping;
            gradient[r] = (0..3).map(|i| j[i][r] * self.residual[i]).sum();
        }

        solve(normal, gradient)
    }
}

/// The `x` for which `m * x = v`, or `None` if `m` is singular.
fn solve(m: [[f64; 3]; 3], v: [f64; 3]) -> Option<[f64; 3]> {
    let determinant = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };

    let whole = determinant(m);
    if whole == 0. || !whole.is_finite() {
        return None;
    }

    Some([0, 1, 2].map(|column| {
        let mut replaced = m;
        for row in 0..3 {
            replaced[row][column] = v[row];
        }

        determinant(replaced) / whole
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Observer;
    use crate::WAVELENGTH_COUNT;

    fn seen(curve: &Curve) -> Color {
        let observer = Observer {
            wavelengths: wavelengths(),
        };

        (0..WAVELENGTH_COUNT)
            .map(|i| {
                let picked = observer.wavelengths_at(i);
                observer.color(&picked, curve.at(picked.micrometers))
            })
            .sum::<Color>()
            / WAVELENGTH_COUNT as F
    }

    #[test]
    fn every_color_survives_the_round_trip() {
        const STEPS: i32 = 8;
        let level = |i: i32| i as F / STEPS as F;
        let mut worst = (0., Color::ZERO, Color::ZERO);

        for r in 0..=STEPS {
            for g in 0..=STEPS {
                for b in 0..=STEPS {
                    let color = Color::new(level(r), level(g), level(b));
                    let back = seen(&Curve::fit(color));
                    let error = (back - color).abs().max_element();
                    if error > worst.0 {
                        worst = (error, color, back);
                    }
                }
            }
        }

        assert!(worst.0 < 0.005, "{} came back as {}", worst.1, worst.2);
    }

    #[test]
    fn grays_are_flat() {
        for level in [0., 0.18, 0.5, 0.73, 1.] {
            let spectrum =
                Curve::fit(Color::splat(level)).at(rtx_prim::Vec4::new(0.4, 0.5, 0.6, 0.7));

            assert!((spectrum - level).abs().max_element() < 2e-3, "{spectrum}");
        }
    }
}
