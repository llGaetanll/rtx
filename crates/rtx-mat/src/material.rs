use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::TextureTable;

use crate::HitRecord;

/// How a surface or medium responds to light.
pub trait Material {
    /// Whether the incoming ray bounces. When it does, `scattered` is the outgoing ray
    /// and `attenuation` the factor to multiply the light at each wavelength by.
    ///
    /// A material that sends each wavelength a different way isolates one of
    /// `wavelengths`, which `attenuation` accounts for.
    #[allow(clippy::too_many_arguments)]
    fn scatter(
        &self,
        _state: &mut RandState,
        _tex_table: &TextureTable<'_>,
        _wavelengths: &mut Wavelengths,
        _incoming: &Ray,
        _rec: &HitRecord,
        _scattered: &mut Ray,
        _attenuation: &mut Spectrum,
    ) -> bool {
        false
    }

    /// Whether the material scatters into essentially one direction. Such a surface is
    /// skipped when sampling lights directly.
    fn is_specular(&self, _rec: &HitRecord) -> bool {
        false
    }

    /// The light given off at the hit point. Black by default.
    fn emitted(
        &self,
        _state: &mut RandState,
        _tex_table: &TextureTable<'_>,
        _wavelengths: &Wavelengths,
        _rec: &HitRecord,
    ) -> Spectrum {
        Spectrum::ZERO
    }
}
