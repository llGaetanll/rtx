#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindSet(u32);

impl KindSet {
    pub const ALL: Self = Self(u32::MAX);

    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn with(self, kind: u32) -> Self {
        Self(self.0 | 1 << kind)
    }

    pub const fn contains(self, kind: u32) -> bool {
        self.0 & (1 << kind) != 0
    }

    pub const fn admits(self, kind: u32, actual: u32) -> bool {
        self.0 == 1 << kind || (self.contains(kind) && actual == kind)
    }
}

impl Default for KindSet {
    fn default() -> Self {
        Self::ALL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_admits_exactly_the_actual_kind() {
        for bits in 1..32u32 {
            let set = KindSet::from_bits(bits);

            for actual in (0..5).filter(|&kind| set.contains(kind)) {
                for kind in 0..5 {
                    assert_eq!(set.admits(kind, actual), kind == actual, "set {bits:#b}");
                }
            }
        }
    }
}
