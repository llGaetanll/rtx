use rtx_prim::KindSet;

use crate::scene_data::SceneData;
use crate::spirv::set_spec_constant;

const PRIMITIVES_ID: u32 = 0;
const MATERIALS_ID: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct Specialization {
    pub primitives: KindSet,
    pub materials: KindSet,
}

impl Specialization {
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
