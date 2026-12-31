; Abstract fold of merge_intent/condition.rs. A merge intent is not an
; authorization or an operation. The independent trusted flag is only
; one condition for reporting the requested annotation.
(set-logic QF_LIA)
(declare-const seen Bool)
(declare-const firstPlatform Bool)
(declare-const allAuto Bool)
(declare-const allSupported Bool)
(declare-const trusted Bool)
(declare-const memberAuto Bool)
(declare-const memberPr Bool)
(declare-const memberPlatform Bool)
; Empty-prefix logic is represented by vacuous conjunctions.
(assert (=> (not seen) (and allAuto allSupported)))
(define-fun result ((s Bool) (a Bool) (m Bool) (t Bool)) Int
  (ite (not s) 0 (ite (not a) 1 (ite (not m) 2 (ite (not t) 3 4)))))
(define-fun nextFirst () Bool (ite seen firstPlatform memberPlatform))
(define-fun nextAuto () Bool (and allAuto memberAuto))
(define-fun nextSupported () Bool
  (and allSupported memberPr (or (not seen) (= firstPlatform memberPlatform))))
(define-fun before () Int (result seen allAuto allSupported trusted))
(define-fun after () Int (result true nextAuto nextSupported trusted))

; An empty group has no intent; it is not a positive request.
(push)
(assert (not seen))
(assert (distinct before 0))
(check-sat)
(pop)
; The first member fixes the mode and initializes both conjunctions.
(push)
(assert (not seen))
(assert (or (distinct nextFirst memberPlatform)
            (distinct nextAuto memberAuto) (distinct nextSupported memberPr)))
(check-sat)
(pop)
; A member opting out, once observed, cannot be masked by later members.
(push)
(assert (or (and seen (not allAuto)) (not memberAuto)))
(assert (distinct after 1))
(check-sat)
(pop)
; An unsupported PR/mode observation cannot be repaired by the fold.
(push)
(assert (or (and seen (not allSupported)) (not memberPr)
            (and seen (distinct memberPlatform firstPlatform))))
(assert (or nextSupported (= after 4)))
(check-sat)
(pop)
; Even unanimous supported intent does not bypass the trusted policy.
(push)
(assert (not trusted))
(assert (= after 4))
(check-sat)
(pop)
; Every new member must itself opt in and agree with the retained mode
; for the positive annotation.
(push)
(assert (= after 4))
(assert (or (not memberAuto) (not memberPr)
            (distinct memberPlatform nextFirst) (not trusted)))
(check-sat)
(pop)
; The same condition is inductive for an arbitrary member already in
; the prefix; this checks unbounded finite traversal at the model level.
(declare-const witnessAuto Bool)
(declare-const witnessPr Bool)
(declare-const witnessPlatform Bool)
(push)
(assert seen)
(assert (=> allAuto witnessAuto))
(assert (=> allSupported (and witnessPr (= witnessPlatform firstPlatform))))
(assert (= after 4))
(assert (or (not witnessAuto) (not witnessPr)
            (distinct witnessPlatform nextFirst)))
(check-sat)
(pop)
; Unanimity, one supported mode and trusted policy yield a request.
(push)
(assert (and nextAuto nextSupported trusted))
(assert (distinct after 4))
(check-sat)
(pop)
; Policy changes only the annotation of a fully supported unanimous
; group. They cannot turn an opt-out or unsupported mode into a request.
(push)
(assert (or (not nextAuto) (not nextSupported)))
(assert (distinct (result true nextAuto nextSupported false)
                  (result true nextAuto nextSupported true)))
(check-sat)
(pop)
; Concatenation of two nonempty summaries cannot merge permissions:
; both conjunctions and the common mode must hold for their union.
(declare-const otherAuto Bool)
(declare-const otherSupported Bool)
(declare-const otherPlatform Bool)
(define-fun unionAuto () Bool (and allAuto otherAuto))
(define-fun unionSupported () Bool
  (and allSupported otherSupported (= firstPlatform otherPlatform)))
(push)
(assert seen)
(assert (= (result true unionAuto unionSupported trusted) 4))
(assert (or (distinct before 4)
            (distinct (result true otherAuto otherSupported trusted) 4)))
(check-sat)
(pop)

; Reachability controls: empty, first positive, member opt-out overrides
; unsupported mode, mixed mode, no trusted policy, independent denial,
; and compatible or incompatible union.
(push)
(assert (and (not seen) (= before 0)))
(check-sat)
(pop)
(push)
(assert (and (not seen) memberAuto memberPr trusted (= after 4)))
(check-sat)
(pop)
(push)
(assert (and seen allAuto allSupported (not memberAuto) (not memberPr)
             trusted (= after 1)))
(check-sat)
(pop)
(push)
(assert (and seen allAuto allSupported memberAuto memberPr
             (distinct memberPlatform firstPlatform) trusted (= after 2)))
(check-sat)
(pop)
(push)
(assert (and nextAuto nextSupported (not trusted) (= after 3)))
(check-sat)
(pop)
(push)
(assert (and seen (not allAuto) memberAuto memberPr trusted (= after 1)))
(check-sat)
(pop)
(push)
(assert (and seen (= before 4) otherAuto otherSupported
             (= firstPlatform otherPlatform)
             (= (result true unionAuto unionSupported trusted) 4)))
(check-sat)
(pop)
(push)
(assert (and seen (= before 4) otherAuto otherSupported
             (distinct firstPlatform otherPlatform)
             (= (result true unionAuto unionSupported trusted) 2)))
(check-sat)
(pop)
