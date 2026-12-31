//! Independent executable specifications for budget and merge-intent logic.
//! Kani separately imports production code; these proofs model arithmetic
//! and Boolean transitions, not atomic scheduling or SCM authorization.

use vstd::prelude::*;

verus! {

pub struct BudgetState {
    pub capacity: u64,
    pub available: u64,
    pub held: u64,
    pub pending: u64,
}

impl BudgetState {
    pub open spec fn valid(self) -> bool {
        self.capacity > 0
        && self.available as int + self.held as int == self.capacity as int
        && self.pending <= self.available
    }
}

pub fn initial_budget(capacity: u64) -> (state: BudgetState)
    requires capacity > 0,
    ensures
        state.valid(),
        state.capacity == capacity,
        state.available == capacity,
        state.held == 0,
        state.pending == 0,
{
    BudgetState { capacity, available: capacity, held: 0, pending: 0 }
}

// Only the single dispatcher records a checked request. A possibly stale
// observation may omit refunds, but it may not exceed the current free
// balance or predate the dispatcher's own debit.
pub fn observe_request(state: BudgetState, seen: u64, amount: u64) -> (next: BudgetState)
    requires
        state.valid(),
        state.pending == 0,
        seen <= state.available,
        0 < amount <= state.capacity,
    ensures
        next.valid(),
        next.capacity == state.capacity,
        next.available == state.available,
        next.held == state.held,
        next.pending == if amount <= seen { amount } else { 0 },
{
    let pending = if amount <= seen { amount } else { 0 };
    BudgetState {
        capacity: state.capacity,
        available: state.available,
        held: state.held,
        pending,
    }
}

// The amount belongs to a genuine live permit. Its refund is valid even
// between an accepted check and the dispatcher's later debit.
pub fn refund(state: BudgetState, amount: u64) -> (next: BudgetState)
    requires
        state.valid(),
        0 < amount <= state.held,
    ensures
        next.valid(),
        next.capacity == state.capacity,
        next.available as int == state.available as int + amount as int,
        next.held as int == state.held as int - amount as int,
        next.pending == state.pending,
{
    proof {
        assert(state.available as int + amount as int <= state.capacity as int);
    }
    BudgetState {
        capacity: state.capacity,
        available: state.available + amount,
        held: state.held - amount,
        pending: state.pending,
    }
}

// The successfully checked pending amount is charged exactly once.
pub fn debit(state: BudgetState) -> (next: BudgetState)
    requires
        state.valid(),
        state.pending > 0,
    ensures
        next.valid(),
        next.capacity == state.capacity,
        next.available as int == state.available as int - state.pending as int,
        next.held as int == state.held as int + state.pending as int,
        next.pending == 0,
{
    proof {
        assert(state.held as int + state.pending as int <= state.capacity as int);
    }
    BudgetState {
        capacity: state.capacity,
        available: state.available - state.pending,
        held: state.held + state.pending,
        pending: 0,
    }
}

pub struct Flags {
    pub automerge: bool,
    pub pr: bool,
    pub platform: bool,
}

pub struct IntentState {
    pub seen: bool,
    pub all_auto: bool,
    pub supported: bool,
    pub platform: bool,
}

pub open spec fn empty_valid(state: IntentState) -> bool {
    !state.seen ==> (state.all_auto && state.supported)
}

pub open spec fn step(state: IntentState, member: Flags) -> IntentState {
    IntentState {
        seen: true,
        all_auto: state.all_auto && member.automerge,
        supported: state.supported && member.pr && (!state.seen || member.platform == state.platform),
        platform: if state.seen { state.platform } else { member.platform },
    }
}

// The conjunctions summarize all seen members. A positive summary must
// imply each individual member's conditions.
pub open spec fn entails_member(state: IntentState, member: Flags) -> bool {
    (state.all_auto ==> member.automerge)
    && (state.supported ==> (member.pr && member.platform == state.platform))
}

pub fn initial_intent() -> (state: IntentState)
    ensures
        empty_valid(state),
        !state.seen,
        state.all_auto,
        state.supported,
{
    IntentState { seen: false, all_auto: true, supported: true, platform: false }
}

pub fn append_member(state: IntentState, member: Flags) -> (next: IntentState)
    requires empty_valid(state),
    ensures
        next.seen,
        next.all_auto == step(state, member).all_auto,
        next.supported == step(state, member).supported,
        next.platform == step(state, member).platform,
        empty_valid(next),
        entails_member(next, member),
{
    IntentState {
        seen: true,
        all_auto: state.all_auto && member.automerge,
        supported: state.supported && member.pr && (!state.seen || member.platform == state.platform),
        platform: if state.seen { state.platform } else { member.platform },
    }
}

// Inductive witness: an arbitrary previous member remains entailed
// after any further append. Together with the new-member contract this
// preserves every seen member's restrictions for a finite traversal.
pub proof fn prior_member_preserved(state: IntentState, new_member: Flags, witness: Flags)
    requires
        state.seen,
        entails_member(state, witness),
    ensures
        entails_member(step(state, new_member), witness),
{
}

pub proof fn opt_out_is_absorbing(state: IntentState, member: Flags)
    requires state.seen && !state.all_auto,
    ensures !step(state, member).all_auto,
{
}

pub proof fn unsupported_is_absorbing(state: IntentState, member: Flags)
    requires state.seen && !state.supported,
    ensures !step(state, member).supported,
{
}

// Status 0: no members, 1: member opt-out, 2: unsupported mode,
// 3: trusted policy disabled, 4: requested annotation (not authority).
pub fn intent_status(state: IntentState, trusted: bool) -> (status: u8)
    ensures
        (status == 4) == (state.seen && state.all_auto && state.supported && trusted),
        !trusted ==> status != 4,
        !state.seen ==> status == 0,
        state.seen && !state.all_auto ==> status == 1,
        state.seen && state.all_auto && !state.supported ==> status == 2,
{
    if !state.seen {
        0
    } else if !state.all_auto {
        1
    } else if !state.supported {
        2
    } else if !trusted {
        3
    } else {
        4
    }
}

pub proof fn requested_entails_witness(state: IntentState, trusted: bool, witness: Flags)
    requires
        state.seen && state.all_auto && state.supported && trusted,
        entails_member(state, witness),
    ensures
        witness.automerge && witness.pr,
        witness.platform == state.platform,
{
}

// Root-policy quota restriction is intersection with zero representing
// unlimited. Natural-number specifications make the saturation explicit.
pub open spec fn quota_meet(left: nat, right: nat) -> nat {
    if left == 0 {
        right
    } else if right == 0 {
        left
    } else if left <= right {
        left
    } else {
        right
    }
}

pub open spec fn remaining_slots(limit: nat, used: nat, maximum: nat) -> nat {
    if limit == 0 {
        maximum
    } else if used >= limit {
        0
    } else {
        (limit - used) as nat
    }
}

pub open spec fn min_nat(left: nat, right: nat) -> nat {
    if left <= right { left } else { right }
}

pub proof fn quota_meet_laws(left: nat, right: nat, third: nat)
    ensures
        quota_meet(left, 0) == left,
        quota_meet(left, right) == quota_meet(right, left),
        quota_meet(quota_meet(left, right), third) == quota_meet(left, quota_meet(right, third)),
        (quota_meet(left, right) == 0) == (left == 0 && right == 0),
{
    if left == 0 {
    } else if right == 0 {
    } else if third == 0 {
    }
}

pub proof fn quota_intersection_preserves_the_smaller_remaining(
    left: nat,
    right: nat,
    used: nat,
    maximum: nat,
)
    requires
        maximum > 0,
        left <= maximum,
        right <= maximum,
        used <= maximum,
    ensures
        remaining_slots(quota_meet(left, right), used, maximum)
            == min_nat(remaining_slots(left, used, maximum), remaining_slots(right, used, maximum)),
{
    if left == 0 {
    } else if right == 0 {
    } else if left <= right {
        if used >= right {
        } else if used >= left {
        }
    } else {
        if used >= left {
        } else if used >= right {
        }
    }
}

// Memoized admission is modeled on arbitrary exact path identities in one
// deterministic immutable snapshot. Parser, Rust borrowing and allocation
// are not part of this mathematical specification.
pub open spec fn memo_accept(checked: Set<int>, admitted: Set<int>, key: int) -> bool {
    checked.contains(key) || admitted.contains(key)
}

pub open spec fn memo_next(checked: Set<int>, admitted: Set<int>, key: int) -> Set<int> {
    if memo_accept(checked, admitted, key) { checked.insert(key) } else { checked }
}

pub proof fn memo_step_equivalent(checked: Set<int>, admitted: Set<int>, key: int)
    requires
        checked.subset_of(admitted),
    ensures
        memo_accept(checked, admitted, key) == admitted.contains(key),
        memo_next(checked, admitted, key).subset_of(admitted),
        !admitted.contains(key) ==> memo_next(checked, admitted, key) == checked,
        forall |other: int| other != key ==>
            memo_next(checked, admitted, key).contains(other) == checked.contains(other),
{
    if checked.contains(key) {
        assert(admitted.contains(key));
    }
    if memo_accept(checked, admitted, key) {
        assert(admitted.contains(key));
        assert forall |other: int| #[trigger] checked.insert(key).contains(other)
            implies admitted.contains(other) by {
            if other == key {
            } else {
                assert(checked.contains(other));
                assert(admitted.contains(other));
            }
        }
        assert(checked.insert(key).subset_of(admitted));
    }
}

// Each new planning call starts empty, even when another snapshot has a
// different answer for the same logical path.
pub proof fn memo_fresh_snapshot(admitted: Set<int>, key: int)
    ensures
        Set::<int>::empty().subset_of(admitted),
        memo_accept(Set::<int>::empty(), admitted, key) == admitted.contains(key),
{
}

// Cargo's root-only flag is checked after the exact path predicate, not
// treated as a reusable approval for another manifest or manager.
pub proof fn memo_exact_root(root: bool, checked: bool, admitted: bool)
    requires
        checked ==> admitted,
    ensures
        (root && (checked || admitted)) == (root && admitted),
        ((checked || (root && (checked || admitted))) ==> admitted),
        !root ==> !(root && (checked || admitted)),
{
}

pub open spec fn stage_row_accept(expected: Set<int>, seen: Set<int>, key: int, header_ok: bool) -> bool {
    header_ok && expected.contains(key) && !seen.contains(key)
}

pub open spec fn stage_row_next(expected: Set<int>, seen: Set<int>, key: int, header_ok: bool) -> Set<int> {
    if stage_row_accept(expected, seen, key, header_ok) { seen.insert(key) } else { seen }
}

pub proof fn stage_row_invariant(expected: Set<int>, seen: Set<int>, key: int, header_ok: bool)
    requires
        seen.subset_of(expected),
    ensures
        stage_row_next(expected, seen, key, header_ok).subset_of(expected),
        seen.subset_of(stage_row_next(expected, seen, key, header_ok)),
        stage_row_accept(expected, seen, key, header_ok) ==>
            stage_row_next(expected, seen, key, header_ok).contains(key),
        stage_row_accept(expected, seen, key, header_ok) ==>
            !stage_row_accept(expected, stage_row_next(expected, seen, key, header_ok), key, header_ok),
        !stage_row_accept(expected, seen, key, header_ok) ==>
            stage_row_next(expected, seen, key, header_ok) == seen,
        forall |other: int| other != key ==>
            #[trigger] stage_row_next(expected, seen, key, header_ok).contains(other) == seen.contains(other),
{
    if stage_row_accept(expected, seen, key, header_ok) {
        assert(expected.contains(key));
        assert forall |other: int| #[trigger] seen.insert(key).contains(other)
            implies expected.contains(other) by {
            if other != key {
                assert(seen.contains(other));
            }
        }
        assert(seen.insert(key).subset_of(expected));
        assert forall |other: int| #[trigger] seen.contains(other)
            implies seen.insert(key).contains(other) by {};
        assert(seen.subset_of(seen.insert(key)));
    }
}

// Independent finite mathematical cardinality; exact canonical path
// identities and complete source roster are input premises. No Rust map,
// parser, Git/OID, receipt byte or authorization consequence is asserted.
pub proof fn stage_finite_progress(expected: Set<int>, seen: Set<int>, key: int, header_ok: bool)
    requires
        seen.subset_of(expected),
    ensures
        stage_row_next(expected, seen, key, header_ok).len() <= expected.len(),
        stage_row_accept(expected, seen, key, header_ok) ==>
            stage_row_next(expected, seen, key, header_ok).len() == seen.len() + 1,
        !stage_row_accept(expected, seen, key, header_ok) ==>
            stage_row_next(expected, seen, key, header_ok).len() == seen.len(),
{
    stage_row_invariant(expected, seen, key, header_ok);
    if stage_row_accept(expected, seen, key, header_ok) {
        assert(!seen.contains(key));
        assert(seen.insert(key).len() == seen.len() + 1);
    }
    assert(stage_row_next(expected, seen, key, header_ok).subset_of(expected));
    vstd::set_lib::lemma_len_subset(stage_row_next(expected, seen, key, header_ok), expected);
}

// A completed raw parser must check equality, not just subset. Actual
// complete Git diff semantics and candidate bytes are separate boundaries.
pub proof fn stage_exact_final(expected: Set<int>, seen: Set<int>, selected: Set<int>, key: int)
    requires
        expected == selected,
        seen == expected,
    ensures
        seen.contains(key) == selected.contains(key),
        seen.subset_of(selected),
        selected.subset_of(seen),
{
}

fn main() {}

}
