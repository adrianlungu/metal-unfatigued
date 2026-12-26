//! Repairs numbers that are not numbers (NaN).

/// Put the last good value back wherever `now` has a NaN, and remember the good
/// ones. Returns whether anything had to be repaired. Without a good value
/// `now` stays as it is.
pub fn mend(now: &mut [f32], good: &mut [f32]) -> bool {
    let mut mended = false;
    for (now, good) in now.iter_mut().zip(good) {
        if !now.is_nan() {
            *good = *now;
        } else if !good.is_nan() {
            *now = *good;
            mended = true;
        }
    }
    mended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nan_becomes_the_last_good_value() {
        let mut good = [f32::NAN; 3];
        assert!(!mend(&mut [1.0, 2.0, 3.0], &mut good));
        let mut now = [4.0, f32::NAN, -f32::NAN];
        assert!(mend(&mut now, &mut good));
        assert_eq!(now, [4.0, 2.0, 3.0]);
        assert_eq!(good, [4.0, 2.0, 3.0]);
    }

    #[test]
    fn what_was_never_good_stays() {
        let (mut now, mut good) = ([f32::NAN], [f32::NAN]);
        assert!(!mend(&mut now, &mut good));
        assert!(now[0].is_nan());
    }
}
