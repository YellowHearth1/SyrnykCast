//! The `Range` header of a file request (RFC 9110, section 14). Anyone can send any header, so
//! the answer must never point outside the file: this module is checked by proptest in
//! `scripts/check.sh` and by the `http_range` fuzz target (В-714).

/// The part of a file a `Range` header asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// No range, another unit or several ranges: the whole file, `200`.
    Whole,
    /// One range: the first and the last byte, both included, always inside the file: `206`.
    Part(u64, u64),
    /// Outside the file or not understood as one range: `416`.
    Unsatisfiable,
}

/// Reads a `Range` header for a file of `len` bytes. One range is served (`bytes=a-b`, `bytes=a-`
/// or `bytes=-n`), which is what browsers send for video; several ranges get the whole file, as
/// RFC 9110 allows. A number is digits only: a sign or anything else is not understood.
#[must_use]
pub fn wanted(header: Option<&str>, len: u64) -> Wanted {
    let Some(spec) = header.and_then(|value| value.trim().strip_prefix("bytes=")) else {
        return Wanted::Whole;
    };
    if spec.contains(',') {
        return Wanted::Whole;
    }
    let Some((first, last)) = spec.trim().split_once('-') else {
        return Wanted::Unsatisfiable;
    };
    let (first, last) = (first.trim(), last.trim());
    let range = match (first.is_empty(), last.is_empty()) {
        // The last n bytes.
        (true, false) => match number(last) {
            Some(0) | None => None,
            Some(count) => Some((len.saturating_sub(count), len.saturating_sub(1))),
        },
        (false, true) => number(first).map(|start| (start, len.saturating_sub(1))),
        (false, false) => match (number(first), number(last)) {
            (Some(start), Some(end)) if start <= end => {
                Some((start, end.min(len.saturating_sub(1))))
            }
            _ => None,
        },
        (true, true) => None,
    };
    match range {
        Some((start, end)) if len > 0 && start < len => Wanted::Part(start, end),
        _ => Wanted::Unsatisfiable,
    }
}

/// `1*DIGIT` of RFC 9110; `u64::from_str` alone would also take a leading `+`.
fn number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn one_range_of_a_file_is_understood() {
        assert_eq!(wanted(None, 1000), Wanted::Whole);
        assert_eq!(wanted(Some("bytes=0-"), 1000), Wanted::Part(0, 999));
        assert_eq!(wanted(Some("bytes=100-199"), 1000), Wanted::Part(100, 199));
        assert_eq!(wanted(Some("bytes=900-5000"), 1000), Wanted::Part(900, 999));
        assert_eq!(wanted(Some("bytes=-100"), 1000), Wanted::Part(900, 999));
        assert_eq!(wanted(Some("bytes=-5000"), 1000), Wanted::Part(0, 999));
        assert_eq!(wanted(Some("bytes=0-0"), 1), Wanted::Part(0, 0));
        assert_eq!(wanted(Some(" bytes= 5 - 9 "), 1000), Wanted::Part(5, 9));
    }

    #[test]
    fn ranges_outside_the_file_or_broken_ones_are_refused() {
        assert_eq!(wanted(Some("bytes=1000-"), 1000), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=200-100"), 1000), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=-0"), 1000), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=-"), 1000), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=a-b"), 1000), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=0-"), 0), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=+5-10"), 1000), Wanted::Unsatisfiable);
        assert_eq!(wanted(Some("bytes=-+5"), 1000), Wanted::Unsatisfiable);
        assert_eq!(
            wanted(Some("bytes=99999999999999999999-"), 1000),
            Wanted::Unsatisfiable
        );
        // Other units and several ranges get the whole file.
        assert_eq!(wanted(Some("items=0-1"), 1000), Wanted::Whole);
        assert_eq!(wanted(Some("bytes=0-1,5-6"), 1000), Wanted::Whole);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(5000))]

        /// Whatever arrives, a part lies inside the file and holds at least one byte.
        #[test]
        fn a_part_never_leaves_the_file(header in "(bytes=)?[ 0-9+,=a-z-]{0,24}", len in prop_oneof![0u64..4, any::<u64>()]) {
            if let Wanted::Part(first, last) = wanted(Some(&header), len) {
                prop_assert!(first <= last, "{header:?} {len}");
                prop_assert!(last < len, "{header:?} {len}");
            }
        }

        /// Any text at all, not only header-like text, gives an answer without a panic.
        #[test]
        fn any_text_is_answered(header in any::<String>(), len: u64) {
            let _ = wanted(Some(&header), len);
        }

        /// `bytes=a-b` follows RFC 9110: the end is cut to the file, a start past it is refused.
        #[test]
        fn a_closed_range_follows_the_rule(a in 0u64..2000, span in 0u64..2000, len in 0u64..2000) {
            let b = a + span;
            let expected = if a < len { Wanted::Part(a, b.min(len - 1)) } else { Wanted::Unsatisfiable };
            prop_assert_eq!(wanted(Some(&format!("bytes={a}-{b}")), len), expected);
        }

        /// `bytes=-n` is the last n bytes, or the whole file when it is shorter.
        #[test]
        fn a_suffix_is_the_end_of_the_file(n in 1u64..3000, len in 1u64..2000) {
            prop_assert_eq!(wanted(Some(&format!("bytes=-{n}")), len), Wanted::Part(len.saturating_sub(n), len - 1));
        }
    }
}
