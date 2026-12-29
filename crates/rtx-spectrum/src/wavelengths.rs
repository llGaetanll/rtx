use rtx_prim::F;

use crate::Spectrum;

/// The four wavelengths a path carries light at.
#[derive(Clone, Copy, Debug)]
pub struct Wavelengths {
    pub micrometers: Spectrum,

    /// Entry of the wavelength table that the first came from.
    pub index: u32,

    /// Whether only the first still carries light.
    pub single: bool,
}

impl Wavelengths {
    /// Drop all but the first wavelength, for a surface that sends each a different
    /// way.
    ///
    /// Returns the factor to multiply the light the path carries by, which counts the
    /// first four times over to make up for the rest. It is one if they were already
    /// dropped.
    pub fn isolate(&mut self) -> Spectrum {
        if self.single {
            return Spectrum::ONE;
        }

        self.single = true;

        Spectrum::new(4., 0., 0., 0.)
    }

    /// The wavelength that `isolate` keeps, in micrometers.
    pub fn primary(&self) -> F {
        self.micrometers.x
    }
}
