//! Pure all-member merge intent fold. No parsing, repository data or I/O.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Flags {
    pub(super) automerge: bool,
    pub(super) platform: bool,
    pub(super) pr: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Summary {
    MemberOptOut,
    UnsupportedMode,
    DisabledByTrustedPolicy { platform: bool },
    Requested { platform: bool },
}

/// Retain only three booleans while traversing an arbitrary member iterator.
/// A positive request requires every member and the independent policy.
pub(super) fn summarize(
    members: impl IntoIterator<Item = Flags>,
    trusted: bool,
) -> Option<Summary> {
    let mut members = members.into_iter();
    let first = members.next()?;
    let mut all_automerge = first.automerge;
    let mut supported_mode = first.pr;
    for member in members {
        all_automerge &= member.automerge;
        supported_mode &= member.pr && member.platform == first.platform;
    }
    Some(if !all_automerge {
        Summary::MemberOptOut
    } else if !supported_mode {
        Summary::UnsupportedMode
    } else if !trusted {
        Summary::DisabledByTrustedPolicy {
            platform: first.platform,
        }
    } else {
        Summary::Requested {
            platform: first.platform,
        }
    })
}
