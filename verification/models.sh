#!/usr/bin/env bash
# Require both the proof obligations and the satisfiable witness queries.
set -euo pipefail
cd "$(dirname "$0")"
verify_model() {
    local name=$1 proofs=$2 witnesses=$3 actual expected
    expected=$(
        for ((i=0; i<proofs; i++)); do echo unsat; done
        for ((i=0; i<witnesses; i++)); do echo sat; done
    )
    local status=0
    actual=$(z3 -T:60 -smt2 "$name.smt2") || status=$?
    if (( status != 0 )); then
        printf 'Solver failed for %s (exit %s):\n%s\n' "$name" "$status" "$actual" >&2
        exit 1
    fi
    if [[ "$actual" != "$expected" ]]; then
        echo "Unexpected solver results for $name" >&2
        exit 1
    fi
    echo "$name passed ($proofs proofs, $witnesses controls)"
}
verify_model supervisor 6 6
verify_model refund_window 4 4
verify_model fifo_rank 4 3
verify_model fifo_progress 5 3
verify_model batch_stalls 5 3
verify_model approval_window 7 4
verify_model recovery_move 5 4
verify_model activation_retry 8 7
verify_model permit_pair 6 6
verify_model preview_recovery 10 10
verify_model cohort_coverage 14 10
verify_model leaf_binding 12 8
verify_model merge_intent 10 8
verify_model graph_topology 10 7
verify_model go_history 17 10
verify_model npm_lock_only 15 7
verify_model terraform_platforms 17 6
verify_model pip_hash_roster 25 9
verify_model scoped_grant 24 10
verify_model paired_owners 25 13
verify_model nuget_leaf_roster 24 9
verify_model unlocked_memo 18 7
verify_model go_leaf_roster 26 12
verify_model swift_raw_spans 27 13
verify_model reviewed_stage 20 11
verify_model pnpm_workspace_stage 16 10
verify_model npm_range_batch 10 9
verify_model ordinary_membership 11 7
verify_model calendar_arithmetic 19 9
verify_model uv_pair_roster 12 8
verify_model node_stage_owner 13 10
verify_model npm_lock_only_stage 7 7
verify_model joint_membership 11 8
