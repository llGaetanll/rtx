use bytemuck::Pod;
use bytemuck::Zeroable;
use rtx_prim::KindSet;
use rtx_prim::RandState;
use rtx_prim::Ray;
use rtx_spectrum::Spectrum;
use rtx_spectrum::Wavelengths;
use rtx_tex::TextureTable;

use crate::Dielectric;
use crate::DiffuseLight;
use crate::HitRecord;
use crate::Isotropic;
use crate::Lambertian;
use crate::Material;
use crate::Metal;

/// The values of `MaterialInfo::kind`. Integers rather than an enum because every
/// bit pattern of an uploaded type has to be valid.
pub mod material_kind {
    pub const LAMBERTIAN: u32 = 0;
    pub const METAL: u32 = 1;
    pub const DIELECTRIC: u32 = 2;
    pub const DIFFUSE_LIGHT: u32 = 3;
    pub const ISOTROPIC: u32 = 4;
}

/// A reference to a material: which array of the `MaterialTable`, and where in it.
#[derive(Clone, Copy, Default, Pod, Zeroable)]
#[repr(C)]
pub struct MaterialInfo {
    pub kind: u32,
    pub index: u32,
}

impl MaterialInfo {
    pub const fn lambertian(index: u32) -> Self {
        Self {
            kind: material_kind::LAMBERTIAN,
            index,
        }
    }

    pub const fn metal(index: u32) -> Self {
        Self {
            kind: material_kind::METAL,
            index,
        }
    }

    pub const fn dielectric(index: u32) -> Self {
        Self {
            kind: material_kind::DIELECTRIC,
            index,
        }
    }

    pub const fn diffuse_light(index: u32) -> Self {
        Self {
            kind: material_kind::DIFFUSE_LIGHT,
            index,
        }
    }

    pub const fn isotropic(index: u32) -> Self {
        Self {
            kind: material_kind::ISOTROPIC,
            index,
        }
    }
}

/// Every material in a scene, grouped by kind. As a `Material`, it dispatches to the
/// one the hit record refers to.
#[derive(Default)]
pub struct MaterialTable<'a> {
    pub lambertians: &'a [Lambertian],
    pub metals: &'a [Metal],
    pub dielectrics: &'a [Dielectric],
    pub diffuse_lights: &'a [DiffuseLight],
    pub isotropics: &'a [Isotropic],

    /// The kinds the scene uses, which must include that of every hit.
    pub kinds: KindSet,
}

impl Material for MaterialTable<'_> {
    fn scatter(
        &self,
        state: &mut RandState,
        tex_table: &TextureTable<'_>,
        wavelengths: &mut Wavelengths,
        incoming: &Ray,
        rec: &HitRecord,
        scattered: &mut Ray,
        attenuation: &mut Spectrum,
    ) -> bool {
        let index = rec.mat.index as usize;

        if self.kinds.admits(material_kind::LAMBERTIAN, rec.mat.kind) {
            self.lambertians[index].scatter(
                state,
                tex_table,
                wavelengths,
                incoming,
                rec,
                scattered,
                attenuation,
            )
        } else if self.kinds.admits(material_kind::METAL, rec.mat.kind) {
            self.metals[index].scatter(
                state,
                tex_table,
                wavelengths,
                incoming,
                rec,
                scattered,
                attenuation,
            )
        } else if self.kinds.admits(material_kind::DIELECTRIC, rec.mat.kind) {
            self.dielectrics[index].scatter(
                state,
                tex_table,
                wavelengths,
                incoming,
                rec,
                scattered,
                attenuation,
            )
        } else if self.kinds.admits(material_kind::ISOTROPIC, rec.mat.kind) {
            self.isotropics[index].scatter(
                state,
                tex_table,
                wavelengths,
                incoming,
                rec,
                scattered,
                attenuation,
            )
        } else {
            false
        }
    }

    fn is_specular(&self, rec: &HitRecord) -> bool {
        let index = rec.mat.index as usize;

        if self.kinds.admits(material_kind::METAL, rec.mat.kind) {
            self.metals[index].is_specular(rec)
        } else if self.kinds.admits(material_kind::DIELECTRIC, rec.mat.kind) {
            self.dielectrics[index].is_specular(rec)
        } else {
            false
        }
    }

    fn emitted(
        &self,
        state: &mut RandState,
        tex_table: &TextureTable<'_>,
        wavelengths: &Wavelengths,
        rec: &HitRecord,
    ) -> Spectrum {
        let index = rec.mat.index as usize;

        if self
            .kinds
            .admits(material_kind::DIFFUSE_LIGHT, rec.mat.kind)
        {
            self.diffuse_lights[index].emitted(state, tex_table, wavelengths, rec)
        } else {
            Spectrum::ZERO
        }
    }
}
