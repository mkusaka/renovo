//! Source finite tool bucket: highest ready otherwise latest pending. Tool
//! runtime/artifact authorization is deliberately outside this pure fold.
pub(super) fn select(pending: &[bool]) -> Option<(usize, bool)> {
    pending
        .iter()
        .rposition(|p| !p)
        .map(|index| (index, false))
        .or_else(|| pending.len().checked_sub(1).map(|index| (index, true)))
}

pub(super) fn pending_alternative(
    selected: usize,
    winner_pending: bool,
    index: usize,
    pending: bool,
) -> bool {
    !winner_pending && index > selected && pending
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_nonmajor_highest_ready_and_pending_fallback() {
        assert_eq!(select(&[]), None);
        assert_eq!(select(&[false, true]), Some((0, false)));
        assert_eq!(select(&[true, true]), Some((1, true)));
        assert_eq!(select(&[true, false, true]), Some((1, false)));
        assert!(pending_alternative(1, false, 2, true));
        assert!(!pending_alternative(1, true, 2, true));
        assert!(!pending_alternative(1, false, 0, true));
    }
}
