; Independent Go companion scopes and history-retaining checksum fold.
; Valid component strings, parsed version precedence identities, immutable
; digest identities and exact receipt consumption are abstract assumptions.
; ALL permits strings and Boolean-indexed arrays on both tested Z3 versions.
(set-logic ALL)

(declare-const parent String)
(declare-const component String)
(declare-const extension String)
(declare-const child String)
(declare-const suffix String)
(define-fun owner () String (str.++ parent component "/"))
(define-fun neighbor () String (str.++ parent component extension "/" suffix))
(define-fun nested-directory () String (str.++ owner child "/"))
; A trailing separator excludes a longer sibling with the same stem.
(push)
(assert (and (> (str.len extension) 0) (not (str.contains extension "/"))))
(assert (str.prefixof owner neighbor))
(check-sat)
(pop)

; A go.sum sibling owner matches only its exact directory.
(push)
(assert (> (str.len child) 0))
(assert (= owner nested-directory))
(check-sat)
(pop)

; Workspace/vendor owners include descendants by the delimited prefix.
(push)
(assert (> (str.len child) 0))
(assert (not (str.prefixof owner nested-directory)))
(check-sat)
(pop)

(declare-const before-prefix String)
(declare-const before-suffix String)
(declare-const before-toolchain String)
(declare-const next-prefix String)
(declare-const next-suffix String)
(declare-const next-toolchain String)
(declare-const spans-valid Bool)
(define-fun edited () String (str.++ next-prefix next-toolchain next-suffix))
(define-fun locked-ok () Bool
  (and spans-valid (= before-prefix next-prefix) (= before-suffix next-suffix)))
; An accepted staged toolchain edit changes only the identified span,
; even when the length of that version literal changes.
(push)
(assert locked-ok)
(assert (distinct edited (str.++ before-prefix next-toolchain before-suffix)))
(check-sat)
(pop)

; Key represents one exact (module, semantic precedence) identity; the
; Boolean dimension independently retains ZIP and /go.mod checksum rows.
(define-sort Present () (Array Int (Array Bool Bool)))
(define-sort Values () (Array Int (Array Bool Int)))
(declare-const present Present)
(declare-const row-raw Values)
(declare-const row-digest Values)
(declare-const version-map (Array Int Int))
(declare-const key Int)
(declare-const mode Bool)
(declare-const raw Int)
(declare-const digest Int)
(declare-const count Int)
(declare-const witness Int)
(declare-const witness-mode Bool)
(declare-const later-raw Int)
(define-fun row-present () Bool (select (select present key) mode))
(define-fun known-raw () Int (select version-map key))
(define-fun row-valid () Bool
  (and (<= 0 count 4096) (> raw 0) (> digest 0)
       (=> row-present (and (> known-raw 0)
                            (= known-raw (select (select row-raw key) mode))))))
(define-fun accepted () Bool
  (and row-valid
       (or (= known-raw 0) (= known-raw raw))
       (ite row-present
            (and (= (select (select row-raw key) mode) raw)
                 (= (select (select row-digest key) mode) digest))
            (< count 4096))))
(define-fun write-row () Bool (and accepted (not row-present)))
(define-fun after-present () Present
  (ite write-row (store present key (store (select present key) mode true)) present))
(define-fun after-raw () Values
  (ite write-row (store row-raw key (store (select row-raw key) mode raw)) row-raw))
(define-fun after-digest () Values
  (ite write-row (store row-digest key (store (select row-digest key) mode digest)) row-digest))
(define-fun after-map () (Array Int Int)
  (ite write-row (store version-map key raw) version-map))
(define-fun after-count () Int (+ count (ite write-row 1 0)))

; Existing exact rows may be reused; no stored checksum or raw version
; is replaced even by an otherwise valid proposal.
(push)
(assert (and accepted row-present))
(assert (or (distinct present after-present) (distinct row-raw after-raw)
            (distinct row-digest after-digest) (distinct version-map after-map)
            (distinct count after-count)))
(check-sat)
(pop)

; Induction over any previously retained row, irrespective of key/mode.
(push)
(assert (and accepted (select (select present witness) witness-mode)))
(assert (not (and (select (select after-present witness) witness-mode)
                  (= (select (select after-raw witness) witness-mode)
                     (select (select row-raw witness) witness-mode))
                  (= (select (select after-digest witness) witness-mode)
                     (select (select row-digest witness) witness-mode)))))
(check-sat)
(pop)

; Inserting one checksum kind cannot create or alter the other kind.
(push)
(assert (and write-row (= witness key) (distinct witness-mode mode)))
(assert (or (distinct (select (select after-present witness) witness-mode)
                      (select (select present witness) witness-mode))
            (distinct (select (select after-raw witness) witness-mode)
                      (select (select row-raw witness) witness-mode))
            (distinct (select (select after-digest witness) witness-mode)
                      (select (select row-digest witness) witness-mode))))
(check-sat)
(pop)

; A different raw version spelling at the same existing precedence is held.
(push)
(assert (and (> known-raw 0) (distinct known-raw raw) accepted))
(check-sat)
(pop)

; An accepted new row records exactly its checked raw version and digest.
(push)
(assert write-row)
(assert (not (and (select (select after-present key) mode)
                  (= (select (select after-raw key) mode) raw)
                  (= (select (select after-digest key) mode) digest))))
(check-sat)
(pop)

; Every accepted insertion/reuse fixes the common raw version identity.
(push)
(assert accepted)
(assert (distinct (select after-map key) raw))
(check-sat)
(pop)

; A later insert of the other checksum kind cannot use a different raw
; version at that same normalized precedence.
(push)
(assert (and accepted (distinct later-raw raw)))
(assert (or (= (select after-map key) 0) (= (select after-map key) later-raw)))
(check-sat)
(pop)

; For every arbitrary existing or newly inserted row, its shared raw
; version map stays consistent with that row, including the opposite kind.
(push)
(assert accepted)
(assert (=> (select (select present witness) witness-mode)
            (and (> (select version-map witness) 0)
                 (= (select version-map witness)
                    (select (select row-raw witness) witness-mode)))))
(assert (select (select after-present witness) witness-mode))
(assert (not (and (> (select after-map witness) 0)
                  (= (select after-map witness)
                     (select (select after-raw witness) witness-mode)))))
(check-sat)
(pop)

; A successful insert never exceeds the historical row limit.
(push)
(assert accepted)
(assert (not (<= 0 after-count 4096)))
(check-sat)
(pop)

; Independently reviewed current roots consume their exact receipt before
; the target-update loop. Each successful distinct update then consumes
; its separate exact receipt. This is a cardinality/phase invariant, not
; a proof of the Rust map or the same-key raw-version parser.
(declare-const roots Int)
(declare-const targets Int)
(declare-const roots-seen Int)
(declare-const targets-seen Int)
(declare-const remaining Int)
(define-fun receipt-invariant ((r Int) (t Int) (left Int)) Bool
  (and (<= 1 roots 128) (<= 1 targets 128)
       (<= 0 r roots) (<= 0 t targets)
       (=> (> t 0) (= r roots))
       (= left (- (+ roots targets) r t)) (>= left 0)))
(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (< roots-seen roots) (= targets-seen 0)))
(assert (not (receipt-invariant (+ roots-seen 1) targets-seen (- remaining 1))))
(check-sat)
(pop)

(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (= roots-seen roots) (< targets-seen targets)))
(assert (not (receipt-invariant roots-seen (+ targets-seen 1) (- remaining 1))))
(check-sat)
(pop)

(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (= roots-seen roots) (= targets-seen targets)))
(assert (distinct remaining 0))
(check-sat)
(pop)

(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (< roots-seen roots) (> targets-seen 0)))
(check-sat)
(pop)

; Satisfiable controls exercise a genuinely delimited descendant,
; nonmatching neighbor and a changed length within the toolchain span.
(push)
(assert (and (= parent "service/") (= component "app") (= child "plugin")
             (str.prefixof owner nested-directory) (distinct owner nested-directory)))
(check-sat)
(pop)

(push)
(assert (and (= parent "service/") (= component "app") (= extension "le") (= suffix "go.mod")
             (not (str.prefixof owner neighbor))))
(check-sat)
(pop)

(push)
(assert (and locked-ok (= before-toolchain "go1.27.5") (= next-toolchain "go1.27.12")
             (distinct (str.++ before-prefix before-toolchain before-suffix) edited)))
(check-sat)
(pop)

; An absent row at a new identity may enter history.
(push)
(assert (and write-row (not row-present) (= known-raw 0) (< count 4096)))
(assert (= (select (select after-digest key) mode) digest))
(check-sat)
(pop)

; Existing exact rows remain reusable even at the row limit.
(push)
(assert (and accepted row-present (= count 4096) (= after-count count)))
(check-sat)
(pop)

; A raw version conflict is a reachable rejected input.
(push)
(assert (and row-valid (> known-raw 0) (distinct known-raw raw) (not accepted)))
(check-sat)
(pop)

; The other checksum kind may have its own different digest at the
; same exact raw version and remains unchanged when this kind is added.
(push)
(assert (and write-row (= known-raw raw) (select (select present key) (not mode))
             (= (select (select row-raw key) (not mode)) raw)
             (distinct (select (select row-digest key) (not mode)) digest)))
(check-sat)
(pop)

(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (< roots-seen roots) (= targets-seen 0) (> remaining 0)))
(check-sat)
(pop)

(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (= roots-seen roots) (< targets-seen targets) (> remaining 0)))
(check-sat)
(pop)

(push)
(assert (and (receipt-invariant roots-seen targets-seen remaining)
             (= roots-seen roots) (= targets-seen targets) (= remaining 0)))
(check-sat)
(pop)
