use crate::Instance;
use crate::primitive_kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrimitiveSet(u32);

impl PrimitiveSet {
    pub const ALL: Self = Self(
        1 << primitive_kind::SPHERE | 1 << primitive_kind::QUAD | 1 << primitive_kind::TRIANGLE,
    );

    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub fn of(instances: &[Instance]) -> Self {
        let mut bits = 0;
        for instance in instances {
            bits |= 1 << instance.kind;
        }

        Self(bits)
    }

    pub fn admits(self, kind: u32, instance_kind: u32) -> bool {
        let bit = 1 << kind;

        self.0 == bit || (self.0 & bit != 0 && instance_kind == kind)
    }
}

impl Default for PrimitiveSet {
    fn default() -> Self {
        Self::ALL
    }
}
