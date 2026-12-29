use rtx_prim::F;

use crate::Spectrum;

#[derive(Clone, Copy, Debug)]
pub struct Wavelengths {
    pub micrometers: Spectrum,
    pub index: u32,
    pub single: bool,
}

impl Wavelengths {
    pub fn isolate(&mut self) -> Spectrum {
        if self.single {
            return Spectrum::ONE;
        }

        self.single = true;

        Spectrum::new(4., 0., 0., 0.)
    }

    pub fn primary(&self) -> F {
        self.micrometers.x
    }
}
