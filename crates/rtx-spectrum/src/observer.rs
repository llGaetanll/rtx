use rtx_prim::Color;
use rtx_prim::RandState;
use rtx_prim::rand;

use crate::Spectrum;
use crate::Wavelength;
use crate::Wavelengths;

pub const WAVELENGTH_COUNT: usize = 1024;
const SPACING: usize = WAVELENGTH_COUNT / 4;

#[derive(Clone, Copy)]
pub struct Observer<'a> {
    pub wavelengths: &'a [Wavelength],
}

impl Observer<'_> {
    pub fn sample(&self, state: &mut RandState) -> Wavelengths {
        self.wavelengths_at((rand::rand_u32(state) >> 8) as usize % WAVELENGTH_COUNT)
    }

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

    pub fn color(&self, wavelengths: &Wavelengths, light: Spectrum) -> Color {
        let index = wavelengths.index as usize;

        (self.entry(index, 0).color() * light.x
            + self.entry(index, 1).color() * light.y
            + self.entry(index, 2).color() * light.z
            + self.entry(index, 3).color() * light.w)
            / 4.
    }

    fn entry(&self, index: usize, lane: usize) -> Wavelength {
        self.wavelengths[(index + lane * SPACING) % WAVELENGTH_COUNT]
    }
}
