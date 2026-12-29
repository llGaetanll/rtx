const HEADER_WORDS: usize = 5;
const OP_SPEC_CONSTANT: u32 = 50;
const OP_DECORATE: u32 = 71;
const DECORATION_SPEC_ID: u32 = 1;

pub fn set_spec_constant(words: &mut [u32], spec_id: u32, value: u32) -> bool {
    let mut target = None;
    let mut at = HEADER_WORDS;

    while at < words.len() {
        let opcode = words[at] & 0xffff;
        let len = (words[at] >> 16) as usize;
        if len == 0 || at + len > words.len() {
            return false;
        }

        match (opcode, &words[at + 1..at + len]) {
            (OP_DECORATE, &[id, DECORATION_SPEC_ID, found]) if found == spec_id => {
                target = Some(id);
            }
            (OP_SPEC_CONSTANT, &[_, id, _]) if target == Some(id) => {
                words[at + 3] = value;
                return true;
            }
            _ => {}
        }

        at += len;
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module() -> Vec<u32> {
        let mut words = vec![0x07230203, 0x10500, 0, 10, 0];
        words.extend([4 << 16 | OP_DECORATE, 7, DECORATION_SPEC_ID, 0]);
        words.extend([4 << 16 | OP_DECORATE, 8, DECORATION_SPEC_ID, 3]);
        words.extend([4 << 16 | OP_SPEC_CONSTANT, 1, 7, 100]);
        words.extend([4 << 16 | OP_SPEC_CONSTANT, 1, 8, 200]);

        words
    }

    #[test]
    fn only_the_named_constant_changes() {
        let mut words = module();
        assert!(set_spec_constant(&mut words, 3, 42));

        let mut expected = module();
        *expected.last_mut().unwrap() = 42;
        assert_eq!(words, expected);
    }

    #[test]
    fn a_missing_constant_is_reported() {
        let mut words = module();

        assert!(!set_spec_constant(&mut words, 9, 42));
        assert_eq!(words, module());
    }

    #[test]
    fn the_compiled_shader_has_the_primitives_constant() {
        let mut words = wgpu::util::make_spirv_raw(include_bytes!(env!("shader.spv"))).into_owned();

        assert!(set_spec_constant(
            &mut words,
            crate::gpu::PRIMITIVES_SPEC_ID,
            1
        ));
    }
}
