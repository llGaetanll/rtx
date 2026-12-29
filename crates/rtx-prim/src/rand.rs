use core::borrow::Borrow;

use crate::F;
use crate::Range;

/// The state of the random number generator. Zero is a fixed point that only ever
/// produces zero, so it must never be used as a seed.
pub type RandState = u32;

mod generators {
    use core::ops::BitXorAssign;
    use core::ops::Shl;
    use core::ops::Shr;

    /// The pseudo-random function that advances the state.
    pub fn prf<T>(state: T) -> T
    where
        T: Shl<i32, Output = T> + Shr<i32, Output = T> + BitXorAssign + Copy,
    {
        xorshift(state)
    }

    /// One step of xorshift32.
    ///
    /// See <https://en.wikipedia.org/wiki/Xorshift#Example_implementation>.
    fn xorshift<T>(state: T) -> T
    where
        T: Shl<i32, Output = T> + Shr<i32, Output = T> + BitXorAssign + Copy,
    {
        let mut x = state;

        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;

        x
    }
}

/// A fixed starting state, for reproducible sequences.
pub fn init_state() -> RandState {
    42
}

/// A pseudo-random nonzero `u32`.
pub fn rand_u32(state: &mut RandState) -> RandState {
    *state = generators::prf(*state);

    *state
}

/// A pseudo-random `usize` that spans only the range of a `u32`.
#[cfg(target_pointer_width = "64")]
pub fn rand_usize(state: &mut RandState) -> usize {
    *state = generators::prf(*state);

    *state as usize
}

/// A pseudo-random `usize` in the given range, which must not be empty.
#[cfg(target_pointer_width = "64")]
pub fn rand_usize_range<R>(state: &mut RandState, range: R) -> usize
where
    R: Borrow<Range<usize>>,
{
    let Range { start, end } = range.borrow();

    let u = rand_usize(state);

    start + u % (end - start)
}

/// A pseudo-random `F` in `[0, 1)`.
pub fn rand_f(state: &mut RandState) -> F {
    let x = rand_u32(state);

    let man = x >> (u32::BITS - F::MANTISSA_DIGITS);

    (man as F) / (1u32 << F::MANTISSA_DIGITS) as F
}

/// A pseudo-random `F` in the given range.
pub fn rand_f_range<R>(state: &mut RandState, range: R) -> F
where
    R: Borrow<Range<F>>,
{
    let Range { start, end } = range.borrow();

    let f = rand_f(state);

    start + f * (end - start)
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_rand_u32() {
        let mut state = 42;

        let a = super::rand_u32(&mut state);
        let b = super::rand_u32(&mut state);
        let c = super::rand_u32(&mut state);

        assert_eq!(a, 11355432);
        assert_eq!(b, 2836018348);
        assert_eq!(c, 476557059);
    }

    #[test]
    fn test_rand_f32() {
        let mut state = 42;

        let a = super::rand_f(&mut state);
        let b = super::rand_f(&mut state);
        let c = super::rand_f(&mut state);

        assert_eq!(a, 0.0026438832);
        assert_eq!(b, 0.66031194);
        assert_eq!(c, 0.110957086);
    }
}
