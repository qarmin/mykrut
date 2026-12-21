//! `lexical_sort::natural_lexical_cmp` split in two: the lowercase ASCII transliteration of a name is made once per
//! entry (`fold`), so sorting 100k names compares ready strings instead of transliterating both sides of every pair.

use std::{cmp::Ordering, iter::Peekable, str::Chars};

use lexical_sort::iter::iterate_lexical;

pub fn fold(name: &str) -> Box<str> {
    iterate_lexical(name).collect::<String>().into_boxed_str()
}

/// Orders like `natural_lexical_cmp(a, b)` given `fa = fold(a)` and `fb = fold(b)`.
pub fn cmp(fa: &str, fb: &str, a: &str, b: &str) -> Ordering {
    cmp_folded(fa, fb).then_with(|| a.cmp(b))
}

fn cmp_folded(fa: &str, fb: &str) -> Ordering {
    let (mut left, mut right) = (fa.chars().peekable(), fb.chars().peekable());
    loop {
        match (left.next(), right.next()) {
            (Some(l), Some(r)) if l.is_ascii_digit() && r.is_ascii_digit() => {
                let order = cmp_numbers(l, r, &mut left, &mut right);
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(l), Some(r)) if l != r => return mismatch(l, r),
            (Some(_), Some(_)) => {}
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

/// A run of digits read as a number, the way lexical-sort does (a longer run is greater before the values count).
fn cmp_numbers(
    first_left: char,
    first_right: char,
    left: &mut Peekable<Chars>,
    right: &mut Peekable<Chars>,
) -> Ordering {
    let digit = |c: char| u64::from(c.to_digit(10).unwrap_or(0));
    let (mut lhs, mut rhs) = (digit(first_left), digit(first_right));
    loop {
        match (
            left.peek().copied().filter(char::is_ascii_digit),
            right.peek().copied().filter(char::is_ascii_digit),
        ) {
            (Some(next_left), Some(next_right)) => {
                lhs = lhs.wrapping_mul(10).wrapping_add(digit(next_left));
                rhs = rhs.wrapping_mul(10).wrapping_add(digit(next_right));
                left.next();
                right.next();
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return lhs.cmp(&rhs),
        }
    }
}

fn mismatch(l: char, r: char) -> Ordering {
    match (l.is_alphanumeric(), r.is_alphanumeric()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => l.cmp(&r),
    }
}

#[cfg(test)]
mod tests {
    use lexical_sort::natural_lexical_cmp;

    use super::*;

    #[test]
    fn orders_exactly_like_natural_lexical_cmp() {
        let names = [
            "a",
            "A",
            "b",
            "B",
            "a1",
            "a2",
            "a10",
            "a01",
            "a001",
            "file_9.txt",
            "file_10.txt",
            "File_10.txt",
            "ä",
            " ä",
            "aa",
            "Zażółć",
            "zazolc",
            "ß",
            "ss",
            "Ω",
            "o",
            "50",
            "100",
            "007",
            "7",
            ".hidden",
            "_x",
            "-x",
            "x y",
            "x_y",
            "3½",
            "31/2",
            "",
            "1.10",
            "1.9",
            "img_000.png",
            "img_0.png",
            "日本語",
            "e\u{301}",
            "é",
            "123456789012345",
            "123456789012346",
        ];
        for a in names {
            for b in names {
                assert_eq!(
                    cmp(&fold(a), &fold(b), a, b),
                    natural_lexical_cmp(a, b),
                    "{a:?} vs {b:?}"
                );
            }
        }
    }
}
