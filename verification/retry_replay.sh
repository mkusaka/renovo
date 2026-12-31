#!/usr/bin/env bash
# Compile the scheduler with private proof fragments in one disposable crate.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
{
    echo '#![forbid(unsafe_code)]'
    for source in src/budget.rs verification/{interleaving,cancel_refund,conservation,retry,retry_first,retry_release,retry_finish,retry_replay,queue_history,dispatch_bound,refund_window}.rs; do
        cat "$source"
        echo
    done
} > "$work/combined.rs"
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold "$work/combined.rs" -o "$work/combined"
"$work/combined" --test-threads=1

# Run the same admission and refund assertions as the symbolic pair harness.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/kani.rs -o "$work/pair"
"$work/pair" --exact concrete_permit_restoration

# Independently exercise the default queue with an arbitrary-width request.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/full_width_single.rs -o "$work/single"
"$work/single" --exact concrete_full_width_single_restoration

# Exercise the production all-member fold without the surrounding JSON
# and SCM structures. The symbolic check uses the same assertions.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/merge_intent.rs -o "$work/intent"
"$work/intent" --exact concrete_merge_intent_members

# Exercise the production quota and dashboard restriction functions.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/repository_policy.rs -o "$work/repository_policy"
"$work/repository_policy" --exact concrete_lifecycle_policy_restriction

# Check the exact strict elapsed-time boundary and future-date condition.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/abandonment_condition.rs -o "$work/abandonment"
"$work/abandonment" --exact concrete_abandonment_measurement

# Check exact Gradle channel flags and full-width timestamp ages.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/gradle_condition.rs -o "$work/gradle"
"$work/gradle" --exact concrete_gradle_projection_conditions

# Independently compare Gregorian conversion on boundary/date combinations.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/gradle_calendar.rs -o "$work/gradle-calendar"
"$work/gradle-calendar" --exact concrete_gradle_calendar_conversion
"$work/gradle-calendar" --exact exhaustive_gradle_midnight_dates

# Verify the exact GitHub Actions numeric-tag selection boundary.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/github_action_conditions.rs -o "$work/action-tags"
"$work/action-tags" --exact concrete_github_action_tag_conditions

# Check the fixed shared UTC Node schedule and candidate admission.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/node_lts_conditions.rs -o "$work/node-lts"
"$work/node-lts" --exact concrete_node_lts_schedule_conditions

# Check full-width composite release age and finite group review controls.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_conditions.rs -o "$work/composite"
"$work/composite" --exact concrete_composite_review_conditions

# Check exact composite bucket and reviewed raw-pin source-stage conditions.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_bucket.rs -o "$work/composite-bucket"
"$work/composite-bucket" --exact concrete_composite_bucket_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_raw_pin.rs -o "$work/composite-raw-pin"
"$work/composite-raw-pin" --exact concrete_composite_raw_pin_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_branch_gate.rs -o "$work/composite-branch-gate"
"$work/composite-branch-gate" --exact concrete_composite_branch_membership_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_maintenance.rs -o "$work/composite-maintenance"
"$work/composite-maintenance" --exact concrete_composite_maintenance_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_replacement.rs -o "$work/composite-replacement"
"$work/composite-replacement" --exact concrete_composite_replacement_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_action.rs -o "$work/composite-action"
"$work/composite-action" --exact concrete_composite_action_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_metadata.rs -o "$work/composite-metadata"
"$work/composite-metadata" --exact concrete_composite_metadata_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_release_metadata.rs -o "$work/composite-release-metadata"
"$work/composite-release-metadata" --exact concrete_composite_release_metadata_conditions
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_package_manager_selection.rs -o "$work/composite-package-manager-selection"
"$work/composite-package-manager-selection" --exact concrete_composite_package_manager_selection
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/ordinary_membership_conditions.rs -o "$work/ordinary-membership"
"$work/ordinary-membership" --exact independent_two_member_truth_table
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/npm_literal_spans.rs -o "$work/npm-literal-spans"
"$work/npm-literal-spans" --exact concrete_every_fixed_utf8_span_pair
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/composite_peer_engine_current.rs -o "$work/composite-peer-engine-current"
"$work/composite-peer-engine-current" --exact concrete_composite_peer_engine_current

# Direct bounded concrete checks of the extracted local reviewed-stage conditions.
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold verification/reviewed_stage_conditions.rs -o "$work/reviewed-stage"
"$work/reviewed-stage"

# Isolate the real shared budget, destructor and atomic operations without
# pulling the unrelated JSON, worker and registry dependencies into rustc.
{
    echo '#![forbid(unsafe_code)]'
    awk '
        /^pub struct SupervisorBudget / { active = 1 }
        active && /^    pub fn generate_with_stats\(/ { print "}"; done = 1; exit }
        active && !/^[[:space:]]*\/\/\// { print }
        END { if (!done) exit 1 }
    ' src/dispatch.rs
    cat verification/supervisor_replay.rs
} > "$work/supervisor.rs"
rustc --edition 2024 --test -C link-arg=-fuse-ld=mold "$work/supervisor.rs" -o "$work/supervisor"
"$work/supervisor" --test-threads=1
