//! Read-only reconstruction of independently verified disjoint literal spans.
//! All bytes outside those spans remain verbatim. No filesystem access.
use std::ops::Range;
/// Ordered non-overlapping UTF-8 boundaries are checked before output.
pub(super) fn checked_span(offset: usize, start: usize, end: usize, len: usize) -> bool {
    offset <= start && start < end && end <= len
}
pub(super) fn reconstruct(source: &str, spans: &[(Range<usize>, &str)]) -> Option<String> {
    if spans.is_empty() {
        return None;
    }
    let mut offset = 0;
    let mut output = String::with_capacity(source.len());
    for (span, value) in spans {
        if !checked_span(offset, span.start, span.end, source.len()) {
            return None;
        }
        // Both endpoints must be UTF-8 boundaries, including the skipped
        // original literal. The caller separately verifies the old bytes.
        let unchanged = source.get(offset..span.start)?;
        source.get(span.clone())?;
        output.push_str(unchanged);
        output.push_str(value);
        offset = span.end;
    }
    output.push_str(source.get(offset..)?);
    Some(output)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disjoint_spans_preserve_every_other_byte() {
        let src = "α-A-B-ω";
        assert_eq!(
            reconstruct(src, &[(3..4, "long"), (5..6, "x")]).as_deref(),
            Some("α-long-x-ω")
        );
        assert_eq!(reconstruct(src, &[(3..4, "x"), (3..4, "y")]), None);
        assert_eq!(reconstruct(src, &[(5..6, "x"), (3..4, "y")]), None);
        assert_eq!(reconstruct(src, &[(1..4, "x")]), None);
        assert_eq!(reconstruct(src, &[(3..4, "x"), (5..usize::MAX, "x")]), None);
        assert_eq!(reconstruct(src, &[(3..3, "x")]), None);
        assert_eq!(reconstruct(src, &[]), None);
    }
}
