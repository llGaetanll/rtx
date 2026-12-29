#![cfg_attr(target_arch = "spirv", no_std)]

mod dielectric;
mod diffuse_light;
mod isotropic;
mod lambertian;
mod material;
mod material_table;
mod metal;

mod hit;
mod hit_record;

pub use dielectric::*;
pub use diffuse_light::*;
pub use hit::*;
pub use hit_record::*;
pub use isotropic::*;
pub use lambertian::*;
pub use material::*;
pub use material_table::*;
pub use metal::*;
