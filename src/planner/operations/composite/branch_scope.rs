//! Restricted source-default branch identity for finite ordinary npm buckets.
//! Do not reproduce an arbitrary branch template, merge colliding identities,
//! or treat a rendered name as authorization to operate a branch.
mod gate;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum BranchBucket {
    NonMajor,
    Major,
}

/// Both these buckets use the verified independent major/non-major source
/// defaults. A major-only review does not consume non-major candidates.
pub(super) fn admitted(major_only: bool, bucket: BranchBucket) -> bool {
    gate::admitted(major_only, bucket == BranchBucket::Major)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct CandidateBranch {
    pub(super) bucket: BranchBucket,
    pub(super) branch_name: String,
    pub(super) candidate_group_name: Option<String>,
    pub(super) source_group_slug: Option<String>,
}

fn canonical_segment(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 214
        && !text.starts_with('-')
        && !text.ends_with('-')
        && !text.contains("--")
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Deliberately narrow ASCII subset of source sanitizeDepName. A caller
/// cannot silently collapse punctuation, malformed scopes or Unicode into
/// a branch. Collision detection is a separate group-level gate.
fn sanitize(name: &str) -> Option<String> {
    if let Some(scoped) = name.strip_prefix('@') {
        let (scope, package) = scoped.split_once('/')?;
        if !canonical_segment(scope) || !canonical_segment(package) {
            return None;
        }
        if scope == "types" {
            Some(package.into())
        } else {
            Some(format!("{scope}-{package}"))
        }
    } else {
        canonical_segment(name).then(|| name.to_owned())
    }
}

/// A replacement has its own branch-topic template, not an ordinary
/// major/non-major bucket. Use the same narrow verified name sanitizer.
pub(super) fn replacement_branch(dep_name: &str) -> Option<String> {
    let name = format!("renovate/{}-replacement", sanitize(dep_name)?);
    (name.len() <= 256).then_some(name)
}

/// Source default branch rules are fixed by the raw policy and independently
/// checked catalog. A singleton grouped candidate still uses the group slug
/// to name its branch; source display-group removal happens later.
pub(super) fn render(
    bucket: BranchBucket,
    dep_name: &str,
    group_name: Option<&str>,
    group_slug: Option<&str>,
    new_major: u64,
) -> Option<CandidateBranch> {
    let (topic, slug) = match group_name {
        Some(name) if !name.trim().is_empty() => {
            let slug = match group_slug {
                Some(slug) if canonical_segment(slug) => slug.to_owned(),
                _ => return None,
            };
            let slug = if bucket == BranchBucket::Major {
                format!("major-{slug}")
            } else {
                slug
            };
            (slug.clone(), Some(slug))
        }
        None if group_slug.is_none() => (format!("{}-{new_major}.x", sanitize(dep_name)?), None),
        _ => return None,
    };
    let branch_name = format!("renovate/{topic}");
    (branch_name.len() <= 256).then(|| CandidateBranch {
        bucket,
        branch_name,
        candidate_group_name: group_name.map(str::to_owned),
        source_group_slug: slug,
    })
}

/// A branch-name collision is not evidence of deliberate grouping. Only a
/// singleton or members with the same explicit group label/slug are known.
/// The caller separately holds name collisions across buckets even though
/// the pinned source groups by branch name and could mix those updates.
pub(super) fn membership_reason(branches: &[&CandidateBranch]) -> Option<&'static str> {
    let Some(first) = branches.first() else {
        return gate::membership(0, false, false, false).reason();
    };
    let same_identity = branches
        .iter()
        .all(|branch| branch.bucket == first.bucket && branch.branch_name == first.branch_name);
    let same_labels = branches.iter().all(|branch| {
        branch.candidate_group_name == first.candidate_group_name
            && branch.source_group_slug == first.source_group_slug
    });
    gate::membership(
        branches.len(),
        same_identity,
        same_labels,
        first.candidate_group_name.is_some(),
    )
    .reason()
}

pub(super) fn finite_membership_complete(
    scope_complete: bool,
    identity_checked: bool,
    members: usize,
) -> bool {
    gate::finite_membership_complete(scope_complete, identity_checked, members)
}

pub(super) fn operation_preview(
    scope_complete: bool,
    identity_checked: bool,
    members: usize,
    operations_checked: bool,
) -> bool {
    gate::operation_preview(
        scope_complete,
        identity_checked,
        members,
        operations_checked,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_default_branch_names_do_not_confuse_singletons_or_buckets() {
        assert!(admitted(false, BranchBucket::NonMajor));
        assert!(!admitted(true, BranchBucket::NonMajor));
        assert!(admitted(true, BranchBucket::Major));
        let grouped = |bucket| {
            render(
                bucket,
                "a-tool",
                Some("Shared group"),
                Some("shared-group"),
                2,
            )
            .unwrap()
        };
        assert_eq!(
            grouped(BranchBucket::Major).branch_name,
            "renovate/major-shared-group"
        );
        assert_eq!(
            grouped(BranchBucket::NonMajor).branch_name,
            "renovate/shared-group"
        );
        let single = render(
            BranchBucket::Major,
            "oxlint",
            Some("oxlint monorepo"),
            Some("oxlint-monorepo"),
            2,
        )
        .unwrap();
        assert_eq!(single.branch_name, "renovate/major-oxlint-monorepo");
        assert_eq!(
            single.candidate_group_name.as_deref(),
            Some("oxlint monorepo")
        );
        assert!(finite_membership_complete(true, true, 1));
        assert!(!finite_membership_complete(false, true, 1));
        assert!(!operation_preview(true, true, 1, false));
        assert!(!operation_preview(true, false, 1, true));
    }

    #[test]
    fn sanitizer_and_label_collisions_are_explicit_holds() {
        let standalone = |name| render(BranchBucket::Major, name, None, None, 2).unwrap();
        let a = standalone("@scope/foo");
        let b = standalone("scope-foo");
        assert_eq!(a.branch_name, b.branch_name);
        assert_eq!(
            membership_reason(&[&a, &b]),
            Some("ungrouped_sanitizer_collision")
        );
        assert_eq!(
            standalone("@types/foo").branch_name,
            standalone("foo").branch_name
        );
        let first = render(BranchBucket::Major, "z-tool", Some("Zulu"), Some("same"), 2).unwrap();
        let second = render(
            BranchBucket::Major,
            "a-tool",
            Some("Alpha"),
            Some("same"),
            2,
        )
        .unwrap();
        assert_eq!(
            membership_reason(&[&first, &second]),
            Some("candidate_group_label_collision")
        );
        let third = render(
            BranchBucket::Major,
            "a-tool",
            Some("tools"),
            Some("tools"),
            2,
        )
        .unwrap();
        let fourth = render(
            BranchBucket::NonMajor,
            "z-tool",
            Some("major-tools"),
            Some("major-tools"),
            1,
        )
        .unwrap();
        assert_eq!(third.branch_name, fourth.branch_name);
        assert_eq!(
            membership_reason(&[&third, &fourth]),
            Some("cross_bucket_or_branch_identity_mismatch")
        );
        for bad in [
            "@scope/foo-bar-",
            "tool.name",
            "name__value",
            "/tool",
            "bad--name",
            "日本語",
        ] {
            assert!(render(BranchBucket::Major, bad, None, None, 2).is_none());
        }
    }
}
