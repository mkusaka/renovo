; Track one job from acceptance up to (but not including) its dispatch.
; Count successful dispatches, not polling attempts or elapsed time.
(set-logic QF_LIA)
(declare-const initial Int)
(declare-const rank Int)
(declare-const sent Int)
(declare-const removed Int)
(define-fun inv ((r Int) (s Int) (c Int)) Bool
  (and (>= r 0) (>= s 0) (>= c 0) (= initial (+ r s c))))
(assert (>= initial 0))
(push)
(assert (not (inv initial 0 0)))
(check-sat)
(pop)
(assert (inv rank sent removed))

; Stable cancellation can delete k predecessors. k=0 also covers
; appends, rejected jobs, failed attempts, and permit returns.
(declare-const k Int)
(assert (<= 0 k rank))
(push)
(assert (not (inv (- rank k) sent (+ removed k))))
(check-sat)
(pop)
(push)
(assert (> rank 0))
(assert (not (inv (- rank 1) (+ sent 1) removed)))
(check-sat)
(pop)
; No later arrival can add a successful dispatch ahead of this job.
(push)
(assert (or (> sent initial) (and (= sent initial) (> rank 0))))
(check-sat)
(pop)

; With all outstanding permits returned the next attempt must succeed.
; Every accepted charge fits the original capacity.
(declare-const capacity Int)
(declare-const charge Int)
(declare-const held Int)
(assert (and (<= 1 charge capacity) (<= 0 held capacity)))
(define-fun blocked () Bool (> charge (- capacity held)))
(push)
(assert (= held 0))
(assert blocked)
(check-sat)
(pop)

; Controls: tight bound, bad cancellation, and a genuinely blocked head.
(push)
(assert (and (> initial 0) (= sent initial) (= rank 0)))
(check-sat)
(pop)
(push)
(assert (and (> k 0) (> removed 0) (> sent 0)))
(assert (not (inv rank sent (+ removed k))))
(check-sat)
(pop)
(push)
(assert (and (= rank 0) (= charge capacity) (= held 1) blocked))
(check-sat)
(pop)
