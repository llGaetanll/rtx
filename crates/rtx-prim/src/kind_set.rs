/// A set of kinds of primitive or material, as a bit for each. Kinds are numbered from
/// 0 to 31.
///
/// In the shader the bits are specialization constants naming the kinds a scene uses.
/// Checks of a kind against the set are resolved when the pipeline is built, and the
/// driver deletes the code for kinds that are missing.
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

    /// The set with `kind` added.
    pub const fn with(self, kind: u32) -> Self {
        Self(self.0 | 1 << kind)
    }

    pub const fn contains(self, kind: u32) -> bool {
        self.0 & (1 << kind) != 0
    }

    /// Whether something of kind `actual` is of the given `kind`. Only meaningful when
    /// `actual` is in the set.
    ///
    /// Always false for a kind outside the set, and always true for the only kind in
    /// it, so in both cases the driver can drop the comparison with `actual`.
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
