; Scheduler::dispatch_inner and Permit::drop. Work in mathematical integers
; so wraparound cannot make an invalid arithmetic transition look valid.
(set-logic QF_LIA)
(declare-const cap Int)
(declare-const free Int)
(declare-const held Int)
(declare-const pending Int)
(declare-const amount Int)
(define-fun valid ((f Int) (h Int) (p Int)) Bool
  (and (<= 0 p) (<= p f) (<= f cap) (<= 0 h) (<= h cap) (= (+ f h) cap)))
(assert (and (< 0 cap) (< cap 18446744073709551616)))
(assert (and (< 0 amount) (<= amount cap)))
; A zero pending amount means no successful check is awaiting a debit.
; The initial counter has full capacity and there are no permits.
(push)
(assert (not (valid cap 0 0)))
(check-sat)
(pop)
(assert (valid free held pending))

; The only dispatcher has yet to claim the head. A stale observation can
; omit intervening refunds but cannot predate its own previous debit.
(declare-const seen Int)
(push)
(assert (= pending 0))
(assert (and (<= 0 seen) (<= seen free)))
(assert (not (valid free held (ite (<= amount seen) amount 0))))
(check-sat)
(pop)

; A genuine live permit returns at any time, even between check and debit.
(push)
(assert (<= amount held))
(assert (not (valid (+ free amount) (- held amount) pending)))
(check-sat)
(pop)

; The single checked head is removed and its amount debited exactly once.
(push)
(assert (< 0 pending))
(assert (not (valid (- free pending) (+ held pending) 0)))
(check-sat)
(pop)

; Positive reachability control. A fitting observation, a concurrent
; refund and the later debit must have a joint witness.
(push)
(assert (and (< 0 pending) (<= pending seen) (< seen free) (<= amount held)))
(assert (valid (+ free amount) (- held amount) pending))
(assert (valid (- (+ free amount) pending) (+ (- held amount) pending) 0))
(check-sat)
(pop)
; Negative controls. A second dispatcher may overcommit a checked balance.
(push)
(assert (and (< 0 pending) (<= amount free) (< (- free amount) pending)))
(check-sat)
(pop)
; A replayed refund can exceed the capacity even for a valid first refund.
(push)
(assert (and (<= amount held) (> (+ free amount amount) cap)))
(check-sat)
(pop)
; Allowing an observation older than the last debit can admit too much.
(push)
(assert (and (= pending 0) (< free amount) (<= amount seen) (<= seen cap)))
(check-sat)
(pop)
