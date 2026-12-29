use rtx_prim::KindSet;

use crate::scene_data::SceneData;
use crate::spirv::set_spec_constant;

/// Id of the `primitives` specialization constant of `trace_fs`.
const PRIMITIVES_ID: u32 = 0;

/// Id of the `materials` specialization constant of `trace_fs`.
const MATERIALS_ID: u32 = 1;

/// The kinds of primitive and material the shader is compiled for. The driver leaves out
/// the code for all others.
#[derive(Clone, Copy, Debug)]
pub struct Specialization {
    pub primitives: KindSet,
    pub materials: KindSet,
}

impl Specialization {
    /// The kinds that a scene's instances use.
    pub fn of(scene: &SceneData) -> Self {
        let empty = KindSet::from_bits(0);
        let instances = &scene.instances;

        Self {
            primitives: instances.iter().fold(empty, |set, i| set.with(i.kind)),
            materials: instances
                .iter()
                .fold(empty, |set, i| set.with(i.material.kind)),
        }
    }

    /// Write the kinds into the specialization constants of the shader's SPIR-V. Panics
    /// if it does not have them.
    ///
    /// The words are changed directly because wgpu ignores specialization constants for
    /// shaders passed through as raw SPIR-V.
    pub fn apply(&self, words: &mut [u32]) {
        for (id, kinds) in [
            (PRIMITIVES_ID, self.primitives),
            (MATERIALS_ID, self.materials),
        ] {
            assert!(
                set_spec_constant(words, id, kinds.bits()),
                "the shader has no specialization constant {id}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compiled_shader_can_be_specialized() {
        let mut words = wgpu::util::make_spirv_raw(include_bytes!(env!("shader.spv"))).into_owned();

        Specialization {
            primitives: KindSet::from_bits(1),
            materials: KindSet::from_bits(1),
        }
        .apply(&mut words);
    }
}
