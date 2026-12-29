use rtx_prim::Color;
use rtx_prim::RandState;
use rtx_prim::rand;

use crate::Spectrum;
use crate::Wavelength;
use crate::Wavelengths;

/// Number of entries in the wavelength table.
pub const WAVELENGTH_COUNT: usize = 1024;

/// Entries between one wavelength of a path and the next.
const SPACING: usize = WAVELENGTH_COUNT / 4;

/// Picks the wavelengths a path carries, and turns the light found at them back into
/// RGB.
#[derive(Clone, Copy)]
pub struct Observer<'a> {
    /// The table returned by `wavelengths`, holding `WAVELENGTH_COUNT` entries.
    pub wavelengths: &'a [Wavelength],
}

impl Observer<'_> {
    /// Four wavelengths for a new path, the first of them picked at random.
    pub fn sample(&self, state: &mut RandState) -> Wavelengths {
        self.wavelengths_at((rand::rand_u32(state) >> 8) as usize % WAVELENGTH_COUNT)
    }

    /// The entry at `index` and the three that follow it a quarter of the table apart,
    /// wrapping around at the end.
    pub fn wavelengths_at(&self, index: usize) -> Wavelengths {
        Wavelengths {
            micrometers: Spectrum::new(
                self.entry(index, 0).micrometers,
                self.entry(index, 1).micrometers,
                self.entry(index, 2).micrometers,
                self.entry(index, 3).micrometers,
            ),
            index: index as u32,
            single: false,
        }
    }

    /// The RGB of light arriving at the given wavelengths. Averaged over every choice
    /// of wavelengths, light of one at all of them comes out as exactly white.
    pub fn color(&self, wavelengths: &Wavelengths, light: Spectrum) -> Color {
        let index = wavelengths.index as usize;

        (self.entry(index, 0).color() * light.x
            + self.entry(index, 1).color() * light.y
            + self.entry(index, 2).color() * light.z
            + self.entry(index, 3).color() * light.w)
            / 4.
    }

    /// The table entry of one of the four wavelengths of the path picked by `index`.
    fn entry(&self, index: usize, lane: usize) -> Wavelength {
        self.wavelengths[(index + lane * SPACING) % WAVELENGTH_COUNT]
    }
}
