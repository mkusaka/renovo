; Model the visible states of the local preview recovery CLI after a
; serialized process interruption. Positive identities denote digests;
; zero denotes an absent object. Validity flags abstract the actual
; bounded regular-file and directory checks. Neither filesystem crash
; behavior nor SHA-256 collision resistance is proved by this model.
(set-logic QF_LIA)
(declare-const approved Int)
(declare-const manifest Int)
(declare-const archive Int)
(declare-const saved Int)
(declare-const rootOK Bool)
(declare-const manifestOK Bool)
(declare-const archiveOK Bool)
(declare-const stageExists Bool)
(declare-const stageOK Bool)
(declare-const savedOK Bool)
(declare-const cut Int)
(assert (and (> approved 0) (>= manifest 0) (>= archive 0) (>= saved 0)
             (<= 0 cut 3)))
(assert (=> savedOK (and stageExists (> saved 0))))
; cut 0 before replacement, 1 after replacement before directory sync,
; 2 after sync but no acknowledgement, 3 complete receipt.
(define-fun allowed ((a Int) (m Int) (s Int) (rOK Bool) (mOK Bool)
                    (aOK Bool) (present Bool) (dOK Bool) (sOK Bool)) Bool
  (and rOK mOK aOK (= m approved)
       (ite (= a approved) (or (not present) dOK)
            (and present dOK sOK (= s approved)))))
(define-fun first () Bool
  (allowed archive manifest saved rootOK manifestOK archiveOK
           stageExists stageOK savedOK))
(define-fun renamed () Bool (and first (distinct archive approved) (>= cut 1)))
(define-fun visibleArchive () Int (ite renamed approved archive))
(define-fun visibleSaved () Int (ite renamed 0 saved))
(define-fun synced () Bool (and first (>= cut 2)))
(define-fun receipt () Bool (and first (= cut 3)))

; Another serialized packager may install a complete different pair after
; the first process has finished or exited (not during its operation).
(declare-const writer Bool)
(declare-const other Int)
(assert (and (> other 0) (distinct other approved)))
(define-fun observedArchive () Int (ite writer other visibleArchive))
(define-fun observedManifest () Int (ite writer other manifest))
(define-fun retry () Bool
  (allowed observedArchive observedManifest visibleSaved rootOK
           (or writer manifestOK) (or writer archiveOK)
           stageExists stageOK (and savedOK (not renamed))))
(define-fun retryRename () Bool (and retry (distinct observedArchive approved)))
(define-fun retryArchive () Int (ite retryRename approved observedArchive))

; Denied attempts neither replace the archive nor claim success.
(push)
(assert (not first))
(assert (or renamed receipt (distinct visibleArchive archive)
            (distinct visibleSaved saved)))
(check-sat)
(pop)
; Every rename consumes the exact previously approved saved archive.
(push)
(assert renamed)
(assert (or (not savedOK) (distinct saved approved) (distinct manifest approved)
            (distinct visibleArchive approved) (distinct visibleSaved 0)))
(check-sat)
(pop)
; A receipt requires successful directory sync and the approved pair.
(push)
(assert receipt)
(assert (or (not synced) (distinct visibleArchive approved)
            (distinct manifest approved)))
(check-sat)
(pop)
; Already restored bytes never consume another saved copy.
(push)
(assert (and first (= archive approved)))
(assert (or renamed (distinct visibleSaved saved)))
(check-sat)
(pop)
; A process interrupted before rename leaves the complete recovery
; preconditions available for the same serialized retry.
(push)
(assert (and first (distinct archive approved) (= cut 0) (not writer)))
(assert (or renamed (distinct visibleArchive archive) (not retryRename)
            (distinct retryArchive approved)))
(check-sat)
(pop)
; An interruption after rename has no receipt but requires no further
; rename to confirm the matching pair.
(push)
(assert (and renamed (= cut 1) (not writer)))
(assert (or receipt synced (not retry) retryRename
            (distinct retryArchive approved)))
(check-sat)
(pop)
; Losing the acknowledgement after successful sync is also idempotent.
(push)
(assert (and first (= cut 2) (not writer)))
(assert (or receipt (not synced) (not retry) retryRename
            (distinct retryArchive approved)))
(check-sat)
(pop)
; A different complete pair cannot be overwritten using the stale digest.
(push)
(assert writer)
(assert (or retry retryRename (distinct retryArchive other)))
(check-sat)
(pop)
; Missing or mismatched manifest cannot authorize a restore.
(push)
(assert (distinct manifest approved))
(assert (or first renamed receipt))
(check-sat)
(pop)
; For a required restore, missing or mismatched saved bytes are denied.
(push)
(assert (and (distinct archive approved)
             (or (not savedOK) (distinct saved approved))))
(assert (or first renamed receipt))
(check-sat)
(pop)

; Reachability controls: legitimate replacement, absent canonical archive,
; negative manifest and backup checks, no-op with no staging directory.
(push)
(assert (and receipt renamed (> archive 0)))
(check-sat)
(pop)
(push)
(assert (and (= archive 0) receipt renamed))
(check-sat)
(pop)
(push)
(assert (and rootOK archiveOK stageExists stageOK savedOK (= saved approved)
             (distinct manifest approved) (not first)))
(check-sat)
(pop)
(push)
(assert (and rootOK archiveOK manifestOK (= manifest approved)
             (distinct archive approved) stageExists stageOK savedOK
             (distinct saved approved) (not first)))
(check-sat)
(pop)
(push)
(assert (and (= archive approved) (not stageExists) receipt (not renamed)))
(check-sat)
(pop)
; Invalid existing staging, before/after rename interruptions, lost
; acknowledgement, and stale approval after a complete new package.
(push)
(assert (and (= archive approved) (= manifest approved) rootOK manifestOK archiveOK
             stageExists (not stageOK) (not first)))
(check-sat)
(pop)
(push)
(assert (and first (distinct archive approved) (= cut 0) (not writer) retryRename))
(check-sat)
(pop)
(push)
(assert (and renamed (= cut 1) (not writer) retry (not retryRename)))
(check-sat)
(pop)
(push)
(assert (and renamed (= cut 2) (not writer) retry (not receipt)))
(check-sat)
(pop)
(push)
(assert (and receipt writer (not retry)))
(check-sat)
(pop)
