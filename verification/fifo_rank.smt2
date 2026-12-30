; FIFO rank induction over mathematical integers, independent of queue length.
; Track any two surviving jobs, using zero-based positions i < j.
(set-logic QF_LIA)
(declare-const n Int)
(declare-const i Int)
(declare-const j Int)
(define-fun ordered ((len Int) (a Int) (b Int)) Bool
  (and (<= 0 a) (< a b) (< b len)))
(assert (ordered n i j))

; Enqueue appends at n, retaining every existing pair.
(push)
(assert (not (and (ordered (+ n 1) i j) (ordered (+ n 1) j n))))
(check-sat)
(pop)

; A successful dispatch removes only the first job. Both survive iff i > 0.
(push)
(assert (> i 0))
(assert (not (ordered (- n 1) (- i 1) (- j 1))))
(check-sat)
(pop)

; Stable cancellation removes independent counts strictly before i,
; strictly between i and j, and strictly after j. Neither witness is removed.
(declare-const left Int)
(declare-const middle Int)
(declare-const right Int)
(assert (and (<= 0 left i) (<= 0 middle (- j i 1))
             (<= 0 right (- n j 1))))
(define-fun survivors () Int (- n left middle right))
(define-fun first () Int (- i left))
(define-fun second () Int (- j left middle))
(push)
(assert (not (ordered survivors first second)))
(check-sat)
(pop)

; If i was at the head and remains, cancellation cannot bypass it.
(push)
(assert (= i 0))
(assert (not (= first 0)))
(check-sat)
(pop)

; Positive controls. Remove jobs in every interval and leave the witnesses
; adjacent. Check that a swapped or unadjusted second rank is detectable.
(push)
(assert (and (> left 0) (> middle 0) (> right 0) (= survivors 2)))
(assert (ordered survivors first second))
(check-sat)
(assert (not (ordered survivors second first)))
(check-sat)
(assert (not (ordered survivors first (- j left))))
(check-sat)
(pop)
