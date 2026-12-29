use std::time::Duration;

/// How long drawing one band should take.
const TARGET: Duration = Duration::from_millis(50);

/// Height of the first band, before anything has been timed.
const INITIAL_ROWS: u32 = 16;

/// How many times taller a band may be than the one before it.
const MAX_GROWTH: u32 = 2;

/// How many rows of an image to draw at once, adjusted so that each draw call stays
/// well under the GPU watchdog's limit.
pub struct BandHeight {
    rows: u32,
}

impl BandHeight {
    pub fn new() -> Self {
        Self { rows: INITIAL_ROWS }
    }

    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// Update the height given that drawing `drawn` rows took `elapsed`. It shrinks at once
    /// but grows gradually.
    pub fn adapt(&mut self, drawn: u32, elapsed: Duration) {
        let rows_per_second = drawn as f64 / elapsed.as_secs_f64().max(1e-6);
        let ideal = (rows_per_second * TARGET.as_secs_f64()) as u32;

        self.rows = ideal.clamp(1, self.rows.saturating_mul(MAX_GROWTH));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_bands_grow_gradually() {
        let mut band = BandHeight::new();
        band.adapt(INITIAL_ROWS, Duration::from_millis(1));

        assert_eq!(band.rows(), INITIAL_ROWS * MAX_GROWTH);
    }

    #[test]
    fn slow_bands_shrink_at_once() {
        let mut band = BandHeight { rows: 1000 };
        band.adapt(1000, TARGET * 10);

        assert_eq!(band.rows(), 100);
    }

    #[test]
    fn a_band_is_never_empty() {
        let mut band = BandHeight::new();
        band.adapt(1, Duration::from_secs(60));

        assert_eq!(band.rows(), 1);
    }

    #[test]
    fn a_short_last_band_does_not_shrink_the_next() {
        let mut band = BandHeight { rows: 100 };
        band.adapt(10, TARGET / 10);

        assert_eq!(band.rows(), 100);
    }

    #[test]
    fn growth_does_not_overflow() {
        let mut band = BandHeight { rows: u32::MAX };
        band.adapt(u32::MAX, Duration::ZERO);

        assert_eq!(band.rows(), u32::MAX);
    }
}
