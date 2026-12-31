#!/usr/bin/env bash
# Run scheduler harnesses in a disposable Linux x86-64 toolchain.
set -euo pipefail
umask 077
if [[ $(uname -sm) != 'Linux x86_64' ]]; then
    echo 'Expected x86-64 Linux' >&2
    exit 2
fi
preallocate=false
if [[ ${1:-} == --preallocate-pair ]]; then
    shift
    preallocate=true
    (( $# > 0 )) || exit 2
fi
if (( $# == 0 )); then set -- single_permit_restoration; fi
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -p project/{src,verification}
cp "$root/src/budget.rs" project/src/
declare -A sources
for harness in "$@"; do
    if "$preallocate"; then
        case "$harness" in
            permit_restoration|accepted_pair_restoration|pending_cancellation) ;;
            *) echo 'Expected a pair harness' >&2; exit 2 ;;
        esac
    fi
    case "$harness" in
        refund_before_debit) source_file=interleaving.rs ;;
        refund_during_cancellation) source_file=cancel_refund.rs ;;
        reservation_conservation) source_file=conservation.rs ;;
        encoded_budget) source_file=encoded_budget.rs ;;
        stream_claims) source_file=stream_claims.rs ;;
        small_pair_restoration) source_file=small_pair.rs ;;
        full_width_single_restoration) source_file=full_width_single.rs ;;
        github_action_tag_conditions) source_file=github_action_conditions.rs ;;
        node_lts_schedule_conditions) source_file=node_lts_conditions.rs ;;
        composite_review_conditions) source_file=composite_conditions.rs ;;
        composite_bucket_conditions) source_file=composite_bucket.rs ;;
        composite_raw_pin_floor_conditions) source_file=composite_raw_pin.rs ;;
        composite_branch_membership_conditions) source_file=composite_branch_gate.rs ;;
        composite_maintenance_conditions) source_file=composite_maintenance.rs ;;
        reviewed_stage_widths_and_ascii_byte|reviewed_stage_mode_status) source_file=reviewed_stage_conditions.rs ;;
        composite_replacement_conditions) source_file=composite_replacement.rs ;;
        composite_action_member_conditions) source_file=composite_action.rs ;;
        composite_metadata_timestamp) source_file=composite_metadata.rs ;;
        composite_release_metadata_freshness|composite_release_metadata_filter) source_file=composite_release_metadata.rs ;;
        composite_package_manager_pending_alternative) source_file=composite_package_manager_selection.rs ;;
        composite_peer_engine_single_no_lock) source_file=composite_peer_engine_current.rs ;;
        pm_select_fixed_four_prefixes) source_file=composite_current_small.rs ;;
        ordinary_pending_member_boolean) source_file=ordinary_membership_conditions.rs ;;
        npm_literal_splice_checked_span_bounds) source_file=npm_literal_spans.rs ;;
        merge_intent_members) source_file=merge_intent.rs ;;
        lifecycle_policy_restriction) source_file=repository_policy.rs ;;
        abandonment_measurement) source_file=abandonment_condition.rs ;;
        gradle_projection_conditions) source_file=gradle_condition.rs ;;
        gradle_calendar_safety|gradle_calendar_conversion|gradle_calendar_date_equivalence|gradle_calendar_offset_equivalence) source_file=gradle_calendar.rs ;;
        held_pair_restoration) source_file=held_pair.rs ;;
        held_triple_restoration) source_file=held_triple.rs ;;
        refund_accounting) source_file=refund.rs ;;
        held_admission) source_file=admission.rs ;;
        blocked_retry) source_file=retry.rs ;;
        blocked_cancellation) source_file=blocked_cancel.rs ;;
        retry_first|retry_release|retry_finish) source_file="$harness.rs" ;;
        single_permit_restoration|permit_restoration|accepted_pair_restoration|pending_cancellation)
            source_file=kani.rs ;;
        *) echo 'Unsupported Kani harness' >&2; exit 2 ;;
    esac
    sources[$harness]=$source_file
    case "$source_file" in
        encoded_budget.rs)
            mkdir -p project/src/lockfile/batch
            counter=src/lockfile/batch/encoded.rs
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        stream_claims.rs)
            mkdir -p project/src/sandbox/supervisor/unix
            counter=src/sandbox/supervisor/unix/output.rs
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        merge_intent.rs)
            counter=src/reconcile/lifecycle/merge_intent/condition.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        repository_policy.rs)
            counter=src/reconcile/lifecycle/repository_policy/condition.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        abandonment_condition.rs)
            counter=src/planner/operations/abandonment/condition.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        gradle_condition.rs|gradle_calendar.rs)
            counter="src/registry/gradle/${source_file#gradle_}"
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        composite_conditions.rs)
            for counter in src/planner/operations/composite/condition.rs \
                src/planner/operations/composite/intent/condition.rs; do
                mkdir -p "project/$(dirname "$counter")"
                cp "$root/$counter" "project/$counter"
                sha256sum "project/$counter"
            done
            cp "$root/verification/$source_file" project/verification/ ;;
        composite_bucket.rs|composite_raw_pin.rs|composite_branch_gate.rs|composite_maintenance.rs|composite_replacement.rs|composite_action.rs|composite_metadata.rs)
            case "$source_file" in
                composite_bucket.rs) counter=src/planner/operations/composite/bucket.rs ;;
                composite_raw_pin.rs) counter=src/planner/operations/composite/raw_pin/condition.rs ;;
                composite_branch_gate.rs) counter=src/planner/operations/composite/branch_scope/gate.rs ;;
                composite_maintenance.rs) counter=src/planner/operations/composite/maintenance_branch/condition.rs ;;
                composite_replacement.rs) counter=src/planner/operations/composite/replacement_stage/condition.rs ;;
                composite_action.rs) counter=src/planner/operations/composite/action_stage/condition.rs ;;
                *) counter=src/planner/operations/composite/metadata_stage/condition.rs ;;
            esac
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        reviewed_stage_conditions.rs)
            counter=src/git/reviewed_stage/condition.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        composite_release_metadata.rs)
            counter=src/planner/operations/composite/release_metadata/condition.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        npm_literal_spans.rs)
            counter=src/providers/npm_literal_preview/splice.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        ordinary_membership_conditions.rs)
            counter=src/planner/operations/composite/ordinary_source_branch/membership.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        composite_current_small.rs)
            for counter in src/planner/operations/composite/release_metadata/condition.rs \
                src/planner/operations/composite/release_metadata/package_manager/selection.rs \
                src/planner/operations/composite/release_metadata/peer_engine/current.rs; do
                mkdir -p "project/$(dirname "$counter")"
                cp "$root/$counter" "project/$counter"
                sha256sum "project/$counter"
            done
            cp "$root/verification/$source_file" project/verification/ ;;
        composite_package_manager_selection.rs|composite_peer_engine_current.rs)
            case "$source_file" in
                composite_package_manager_selection.rs) counter=src/planner/operations/composite/release_metadata/package_manager/selection.rs ;;
                *) counter=src/planner/operations/composite/release_metadata/peer_engine/current.rs ;;
            esac
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        node_lts_conditions.rs)
            counter=src/node_lts.rs
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        github_action_conditions.rs)
            counter=src/planner/action_tags.rs
            mkdir -p "project/$(dirname "$counter")"
            cp "$root/$counter" "project/$counter"
            cp "$root/verification/$source_file" project/verification/
            sha256sum "project/$counter" ;;
        small_pair.rs|kani.rs|full_width_single.rs) cp "$root/verification/$source_file" project/verification/ ;;
        *)
            # Append private-state probes without widening production visibility.
            {
                echo '#![forbid(unsafe_code)]'
                cat project/src/budget.rs
                echo
                cat "$root/verification/$source_file"
            } > "project/verification/$source_file" ;;
    esac
done

if "$preallocate"; then
    # Keep every assertion and unwind bound. Vary only the initial allocation
    # so both construction paths use a single maintained proof body.
    file=project/verification/kani.rs
    pattern='Scheduler::new(NonZeroU64::new(capacity).unwrap())'
    [[ $(grep -Fc "$pattern" "$file") == 4 ]]
    sed -i 's/Scheduler::new(NonZeroU64::new(capacity)\.unwrap())/Scheduler::with_pending_capacity(NonZeroU64::new(capacity).unwrap(), 2)/g' "$file"
    [[ $(grep -Fc 'Scheduler::with_pending_capacity(' "$file") == 4 ]]
fi

version=0.69.0
digest=1e1085ea784c153027bc0160b37fc530efbebad31751158f2a8063684de23e35
toolchain=beta-2026-12-22-x86_64-unknown-linux-gnu
compiler='rustc 1.102.0-beta.1 (0330530c0 2026-12-21)'
bundle="$work/kani-$version"
# Local callers may reuse trusted, explicitly chosen caches. Always copy
# and verify the release archive; the default CI path remains disposable.
if [[ -n ${RENOVO_KANI_ARCHIVE:-} ]]; then
    [[ $RENOVO_KANI_ARCHIVE == /* ]]
    cp -- "$RENOVO_KANI_ARCHIVE" kani.tar.gz
else
    curl --disable --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
        --retry 2 --max-time 240 --output kani.tar.gz \
        "https://github.com/model-checking/kani/releases/download/kani-$version/kani-$version-x86_64-unknown-linux-gnu.tar.gz"
fi
printf '%s  kani.tar.gz\n' "$digest" | sha256sum --check -
tar -xzf kani.tar.gz --no-same-owner
[[ $(cat "$bundle/rust-toolchain-version") == "$toolchain" ]]

export RUSTUP_HOME="$work/rustup" CARGO_HOME="$work/cargo"
if [[ -n ${RENOVO_KANI_TOOLCHAIN:-} ]]; then
    [[ $RENOVO_KANI_TOOLCHAIN == /* ]]
    tool=$(realpath -- "$RENOVO_KANI_TOOLCHAIN")
else
    rustup toolchain install --profile minimal --no-self-update "$toolchain"
    tool="$RUSTUP_HOME/toolchains/$toolchain"
fi
[[ -x "$tool/bin/rustc" && -d "$tool/lib" ]]
if [[ $("$tool/bin/rustc" --version) != "$compiler" ]]; then
    echo 'Unexpected Kani compiler version' >&2
    exit 1
fi
ln -s "$tool" "$bundle/toolchain"
export PATH="$bundle/bin:$tool/bin:$PATH"
export LD_LIBRARY_PATH="$tool/lib"
cd project
kani-driver --version
cbmc --version
for harness in "$@"; do
    source_file=${sources[$harness]}
    sha256sum src/budget.rs "verification/$source_file"
    options=()
    if "$preallocate" && [[ "$harness" == permit_restoration ]]; then
        # The only traversal sees at most one queued job. Keep the CBMC
        # unwinding assertions enabled to check the bound itself.
        options=(--unwind 2)
        echo 'Preallocated FIFO, combined case, unwind 2'
    fi
    # The standalone driver otherwise uses the old edition prelude.
    # The production Gradle calendar relies on 2024's TryFrom prelude.
    environment=()
    if [[ "$source_file" == gradle_calendar.rs || "$source_file" == github_action_conditions.rs ||
          "$source_file" == node_lts_conditions.rs || "$source_file" == composite_conditions.rs ||
          "$source_file" == composite_bucket.rs || "$source_file" == composite_raw_pin.rs ||
          "$source_file" == composite_branch_gate.rs || "$source_file" == composite_maintenance.rs ||
          "$source_file" == reviewed_stage_conditions.rs ||
          "$source_file" == composite_replacement.rs || "$source_file" == composite_action.rs ||
          "$source_file" == composite_metadata.rs || "$source_file" == composite_release_metadata.rs ||
          "$source_file" == composite_package_manager_selection.rs || "$source_file" == composite_peer_engine_current.rs ||
          "$source_file" == composite_current_small.rs || "$source_file" == ordinary_membership_conditions.rs ||
          "$source_file" == npm_literal_spans.rs ]]; then
        environment=(env RUSTFLAGS=--edition=2024)
    fi
    timeout --kill-after=5s 600s "${environment[@]}" kani-driver "verification/$source_file" \
        --harness "$harness" --exact --output-format terse "${options[@]}"
done
