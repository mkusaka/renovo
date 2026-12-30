; The transaction sent by git::move_candidate checks HEAD, creates the
; empty destination and deletes the expected source in one update-ref.
; This is a model of serialized successful writes, not a claim about
; intermediate visibility to readers, crash recovery or filesystems.
(set-logic QF_LIA)
; 0 absent, positive exact object identities. Model one fixed ref pair.
(declare-const tip Int)
(declare-const base Int)
(declare-const head Int)
(declare-const src Int)
(declare-const dst Int)
(assert (and (> tip 0) (> base 0) (distinct tip base)
             (>= head 0) (>= src 0) (>= dst 0)))
(define-fun allowed ((h Int) (s Int) (d Int)) Bool
  (and (= h base) (= s tip) (= d 0)))
(define-fun accepted () Bool (allowed head src dst))
(define-fun nextSrc () Int (ite accepted 0 src))
(define-fun nextDst () Int (ite accepted tip dst))
(define-fun owns ((s Int) (d Int)) Bool
  (or (and (= s tip) (= d 0)) (and (= d tip) (= s 0))))
; Invariant covers withdrawal and restoration by exchanging source and destination.
(push)
(assert (owns src dst))
(assert (not (owns nextSrc nextDst)))
(check-sat)
(pop)
; A successful move consumes the only eligible source for same-direction retries.
(push)
(assert accepted)
(assert (allowed head nextSrc nextDst))
(check-sat)
(pop)
; The inverse can undo that move exactly if the observed state is unchanged.
(push)
(assert accepted)
(assert (not (and (allowed head nextDst nextSrc) (= nextDst src) (= nextSrc dst))))
(check-sat)
(pop)
; No write through a changed base, competing source or occupied destination.
(push)
(assert (or (distinct head base) (distinct src tip) (> dst 0)))
(assert (or (distinct src nextSrc) (distinct dst nextDst)))
(check-sat)
(pop)
; A different caller cannot claim the same pair after a successful move.
(declare-const other Int)
(assert (and (> other 0) (distinct other tip)))
(push)
(assert accepted)
(assert (or (= nextDst other) (= nextSrc other)))
(check-sat)
(pop)
; Reachability and fault controls: success, stale base, occupied destination,
; and renewed eligibility after the exact inverse (no perpetual deduplication).
(push)
(assert accepted)
(check-sat)
(pop)
(push)
(assert (and (= src tip) (= dst 0) (> head 0) (distinct head base) (not accepted)))
(check-sat)
(pop)
(push)
(assert (and (= head base) (= src tip) (= dst other) (not accepted)))
(check-sat)
(pop)
(push)
(assert (and accepted (allowed head nextDst nextSrc) (allowed head tip 0)))
(check-sat)
(pop)
