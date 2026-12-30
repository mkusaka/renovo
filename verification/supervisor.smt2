; SupervisorBudget::{new,reserve} and BatchPermit::drop in src/dispatch.rs.
; Interpret successful atomic updates in modification order. The model
; tracks the sum of all live permit sizes, including a just-won debit.
(set-logic QF_BV)
(define-sort Word () (_ BitVec 64))
(define-fun zero () Word (_ bv0 64))
(define-fun wide ((x Word)) (_ BitVec 65) ((_ zero_extend 1) x))
(declare-const cap Word)
(declare-const free Word)
(declare-const held Word)
(declare-const amount Word)
(declare-const other Word)
(assert (distinct cap zero))
; NonZeroU64 permits requests larger than the configured capacity.
(assert (distinct amount zero))
(assert (distinct other zero))
(define-fun valid ((f Word) (h Word)) Bool
  (= (bvadd (wide f) (wide h)) (wide cap)))
; checked_sub returns None on borrow. An unsuccessful request has no
; effect on the counter. CAS retries must re-evaluate this check.
(define-fun fits ((f Word) (a Word)) Bool (bvuge f a))
(define-fun debit ((f Word) (a Word)) Word
  (ite (fits f a) (bvsub f a) f))
(define-fun granted ((f Word) (a Word)) Word
  (ite (fits f a) a zero))

; 1. Initial counter equals capacity with no permit outstanding.
(push)
(assert (not (valid cap zero)))
(check-sat)
(pop)
(assert (valid free held))

; 2. Every admitted debit conserves capacity without a wrapped held sum.
(push)
(assert (fits free amount))
(assert (not (valid (debit free amount) (bvadd held amount))))
(check-sat)
(pop)

; 3. A refusal leaves capacity intact and cannot fit the observed state.
(push)
(assert (not (fits free amount)))
(assert (or (distinct (debit free amount) free)
            (bvule (bvadd (wide held) (wide amount)) (wide cap))))
(check-sat)
(pop)

; 4. fetch_add on return of a live permit cannot wrap the free balance.
(push)
(assert (bvule amount held))
(assert (not (valid (bvadd free amount) (bvsub held amount))))
(check-sat)
(pop)

; 5. Two competing admissions with no intervening return both succeed
; iff their full-width sum fits. Swapping the symbolic names covers
; either order, including the case where both initially observed free.
(push)
(assert (xor (and (fits free amount) (fits (debit free amount) other))
             (bvule (bvadd (wide amount) (wide other)) (wide free))))
(check-sat)
(pop)

; 6. When a debit already fits, an unrelated live permit can return on
; either side of the successful update, yielding the same free balance.
(push)
(assert (and (fits free amount) (bvule other held)))
(assert (or (not (fits (bvadd free other) amount))
            (distinct (bvadd (debit free amount) other)
                      (debit (bvadd free other) amount))))
(check-sat)
(pop)

; Reachability controls: exact fill at MAX, oversized request, retry
; after a refund turns a prior refusal into a successful admission.
(push)
(assert (= cap #xffffffffffffffff))
(assert (= amount cap))
(assert (= (granted free amount) cap))
(assert (= (debit free amount) zero))
(check-sat)
(pop)
(push)
(assert (bvugt amount cap))
(assert (= free cap))
(assert (= (granted free amount) zero))
(check-sat)
(pop)
(push)
(assert (bvule other held))
(assert (not (fits free amount)))
(assert (fits (bvadd free other) amount))
(check-sat)
(pop)

; Fault controls: accepting a stale check, returning a permit twice,
; and using a 64-bit sum to test whether both requests can fit.
(push)
(assert (and (fits free amount) (fits free other)))
(assert (not (fits (debit free amount) other)))
(check-sat)
(pop)
(push)
(assert (bvule amount held))
(assert (bvult (bvadd (bvadd free amount) amount) (bvadd free amount)))
(check-sat)
(pop)
(push)
(assert (and (fits free amount) (fits free other)))
(assert (bvule (bvadd amount other) free))
(assert (bvugt (bvadd (wide amount) (wide other)) (wide free)))
(check-sat)
(pop)
