//! Proofs of the amount parser.
//!
//! Kani cannot examine the text handling in useful time. Kani thus proves the arithmetic of
//! one digit, and native tests compare the full parser with a model.

#[path = "../../../zallet-core/src/components/json_rpc/fixed_point.rs"]
mod code;

/// The largest magnitude that the parser can hold.
const MAX_RESULT: u64 = 999_999_999_999_999_999;

/// FP-1: one more digit gives `10 * value + digit`, or the parser refuses the text.
///
/// The parser holds a value as `mantissa * 10^zeros`. It refuses exactly when a digit other
/// than zero makes the value larger than [`MAX_RESULT`]. By induction, the value is exact
/// after any number of digits.
#[cfg(kani)]
#[kani::proof]
#[kani::solver(kissat)]
#[kani::unwind(20)]
fn one_digit_extends_the_value_exactly() {
    /// The largest number of pending zeros that the proof examines. With this number, each
    /// mantissa other than zero is refused.
    const MAX_ZEROS: usize = 17;

    let before: i64 = kani::any();
    let zeros: usize = kani::any();
    let digit: u8 = kani::any();
    kani::assume(0 <= before && before as u64 <= MAX_RESULT);
    kani::assume(zeros <= MAX_ZEROS && digit <= 9);

    let (mut mantissa, mut pending) = (before, zeros as i64);
    let accepted =
        code::process_mantissa_digit(char::from(b'0' + digit), &mut mantissa, &mut pending);
    kani::cover!(accepted && digit != 0);
    kani::cover!(!accepted);

    if digit == 0 {
        assert!(accepted && mantissa == before && pending == zeros as i64 + 1);
        return;
    }
    let mut exact = before as u128;
    for _ in 0..=zeros {
        exact *= 10;
    }
    assert!(accepted == (exact <= u128::from(MAX_RESULT)));
    if accepted {
        assert!(mantissa as u128 == exact + u128::from(digit) && pending == 0);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{MAX_RESULT, code};

    /// The decimals of an amount in ZEC.
    const DECIMALS: i64 = 8;
    /// The exponents that the parser accepts for a result, after the shift by [`DECIMALS`].
    const SHIFTS: std::ops::Range<i64> = 0..18;

    /// Model: the value of a text in units of `10^-8`, or `None` if the parser refuses it.
    ///
    /// The grammar is that of a JSON number:
    /// `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`
    ///
    /// A text has a value if the value is an integer and is not larger than [`MAX_RESULT`].
    /// A zero has the exponent limit of `ParseFixedPoint` in `zcashd`.
    fn model(text: &str) -> Option<i64> {
        let digits_of = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());

        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (number, exponent) = match text.split_once(['e', 'E']) {
            Some((number, exponent)) => {
                let (minus, exponent) = match exponent.as_bytes().first() {
                    Some(b'-') => (true, &exponent[1..]),
                    Some(b'+') => (false, &exponent[1..]),
                    _ => (false, exponent),
                };
                if !digits_of(exponent) {
                    return None;
                }
                let exponent: i64 = exponent.parse().ok()?;
                (number, if minus { -exponent } else { exponent })
            }
            None => (text, 0),
        };
        let (integer, fraction) = match number.split_once('.') {
            Some((_, "")) => return None,
            Some(parts) => parts,
            None => (number, ""),
        };
        if !digits_of(integer) || (integer.len() > 1 && integer.starts_with('0')) {
            return None;
        }
        if !fraction.is_empty() && !digits_of(fraction) {
            return None;
        }

        let digits = format!("{integer}{fraction}");
        let significant = digits.trim_start_matches('0').trim_end_matches('0');
        if significant.is_empty() {
            let shift = exponent.checked_add(DECIMALS)?;
            return SHIFTS.contains(&shift).then_some(0);
        }
        let zeros = digits.len() - digits.trim_end_matches('0').len();
        let shift = exponent.checked_add(zeros as i64 + DECIMALS - fraction.len() as i64)?;
        if !SHIFTS.contains(&shift) {
            return None;
        }
        let value: u128 = format!("{significant}{}", "0".repeat(shift as usize))
            .parse()
            .ok()?;
        let value = i64::try_from(value)
            .ok()
            .filter(|v| *v as u64 <= MAX_RESULT)?;
        Some(if negative { -value } else { value })
    }

    /// FP-2: the parser equals the model for each short text.
    ///
    /// The alphabet has each symbol of the grammar. `x` stands for all other characters.
    #[test]
    fn the_parser_equals_the_model_for_each_short_text() {
        const ALPHABET: &[u8] = b"0123456789+-.eEx";
        const MAX_LEN: u32 = 6;

        fn check(len: u32, first: usize) {
            let rest = ALPHABET.len().pow(len - 1);
            let mut text = vec![ALPHABET[first]; len as usize];
            for mut n in 0..rest {
                for byte in &mut text[1..] {
                    *byte = ALPHABET[n % ALPHABET.len()];
                    n /= ALPHABET.len();
                }
                let text = std::str::from_utf8(&text).expect("the alphabet is ASCII");
                assert_eq!(
                    code::parse_fixed_point(text, DECIMALS),
                    model(text),
                    "{text}"
                );
            }
        }

        assert_eq!(code::parse_fixed_point("", DECIMALS), None);
        std::thread::scope(|scope| {
            for first in 0..ALPHABET.len() {
                scope.spawn(move || (1..=MAX_LEN).for_each(|len| check(len, first)));
            }
        });
    }

    /// FP-3: the parser equals the model for the largest and the smallest exponents.
    #[test]
    fn the_parser_equals_the_model_for_extreme_exponents() {
        for number in ["0", "1", "-1", "0.00", "1.25", "100"] {
            for exponent in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
                let text = format!("{number}e{exponent}");
                assert_eq!(
                    code::parse_fixed_point(&text, DECIMALS),
                    model(&text),
                    "{text}"
                );
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        /// FP-3: the parser equals the model for long numbers.
        #[test]
        fn the_parser_equals_the_model_for_long_numbers(
            text in "-?(0|[1-9][0-9]{0,18}|[1-9]0{0,18})(\\.([0-9]{1,12}|0{0,12}[0-9]|[0-9]0{0,12}))?([eE][+-]?[0-9]{1,2})?"
        ) {
            prop_assert_eq!(code::parse_fixed_point(&text, DECIMALS), model(&text));
        }

        /// FP-3: the parser equals the model for exponents of up to 25 digits.
        #[test]
        fn the_parser_equals_the_model_for_long_exponents(
            text in "-?(0|[1-9])(\\.[0-9]{1,2})?[eE][+-]?[0-9]{1,25}"
        ) {
            prop_assert_eq!(code::parse_fixed_point(&text, DECIMALS), model(&text));
        }

        /// FP-3: the parser equals the model when zeros and the exponent cancel.
        #[test]
        fn the_parser_equals_the_model_when_zeros_and_exponent_cancel(
            zeros in 0usize..1200, offset in -20i64..20, digits in "[1-9][0-9]{0,4}"
        ) {
            let zeros_text = "0".repeat(zeros);
            let small = format!("0.{zeros_text}{digits}e{}", zeros as i64 + offset);
            let large = format!("{digits}{zeros_text}e{}", offset - zeros as i64);
            for text in [small, large] {
                prop_assert_eq!(code::parse_fixed_point(&text, DECIMALS), model(&text));
            }
        }

        /// FP-4: the parser returns each amount that has eight decimals.
        ///
        /// Zallet prints this format. A unit test of `value_from_zatoshis` examines this.
        #[test]
        fn the_parser_returns_each_amount_with_eight_decimals(value in 0..=MAX_RESULT) {
            let text = format!("{}.{:08}", value / 100_000_000, value % 100_000_000);
            prop_assert_eq!(code::parse_fixed_point(&text, DECIMALS), Some(value as i64));
        }
    }
}
