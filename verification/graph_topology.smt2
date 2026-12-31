; Independent induction for graph-preserving lockfile verification.
; Inspired by NuGet graph.rs's reachable/Kahn checks and exact receipt
; dependency rows. Node keys, edge identities, ranges and validated counts
; are abstract; this does not prove the Rust parsers or native restore.
(set-logic QF_AUFLIA)

; One arbitrary remaining node's exact residual incoming count and the
; edge from the removed ready node. The graph's MAX_EDGES is 4096.
(declare-const old-degree Int)
(declare-const chosen-edge Bool)
(define-fun new-degree () Int (- old-degree (ite chosen-edge 1 0)))
(define-fun degree-valid () Bool
  (and (<= 0 old-degree 4096) (=> chosen-edge (> old-degree 0))))

(push)
(assert degree-valid)
(assert (not (<= 0 new-degree old-degree 4096)))
(check-sat)
(pop)

(push)
(assert (and degree-valid (not chosen-edge)))
(assert (distinct new-degree old-degree))
(check-sat)
(pop)

(push)
(assert (and degree-valid chosen-edge))
(assert (distinct (= new-degree 0) (= old-degree 1)))
(check-sat)
(pop)

; Induction tracks two arbitrary vertices and any edge between them. Old
; processed vertices have lower ranks than the next available rank.
; No edge can reach a previously processed vertex from the remaining set,
; and the chosen ready vertex has no incoming edge from that set.
(declare-const edge Bool)
(declare-const a-old Bool)
(declare-const b-old Bool)
(declare-const a-chosen Bool)
(declare-const b-chosen Bool)
(declare-const a-rank Int)
(declare-const b-rank Int)
(declare-const next-rank Int)
(define-fun a-post () Bool (or a-old a-chosen))
(define-fun b-post () Bool (or b-old b-chosen))
(define-fun a-post-rank () Int (ite a-chosen next-rank a-rank))
(define-fun b-post-rank () Int (ite b-chosen next-rank b-rank))
(define-fun rank-valid () Bool
  (and (>= next-rank 0)
       (not (and a-old a-chosen)) (not (and b-old b-chosen))
       (=> a-old (<= 0 a-rank (- next-rank 1)))
       (=> b-old (<= 0 b-rank (- next-rank 1)))
       (=> (and edge (not a-old)) (not b-old))
       (=> (and edge (not a-old)) (not b-chosen))
       (=> (and edge a-old b-old) (< a-rank b-rank))))

; Removing a ready vertex preserves the no-incoming-edge invariant for
; every remaining/processed vertex pair.
(push)
(assert rank-valid)
(assert (and edge (not a-post) b-post))
(check-sat)
(pop)

; Each edge between any two processed vertices has strictly ascending
; removal rank. When no remaining vertices exist, all edges are ordered.
(push)
(assert rank-valid)
(assert (and edge a-post b-post (not (< a-post-rank b-post-rank))))
(check-sat)
(pop)

; A ready vertex cannot contain a self-loop (both chosen identifies it).
(push)
(assert rank-valid)
(assert (and a-chosen b-chosen edge))
(check-sat)
(pop)

; Arbitrary positive-length path, summarized by ordered endpoints.
; Extending the path preserves strict order. A closing edge would reverse it.
(declare-const path-first Int)
(declare-const path-last Int)
(declare-const path-next Int)
(push)
(assert (and (< path-first path-last) (< path-last path-next)))
(assert (not (< path-first path-next)))
(check-sat)
(pop)

(push)
(assert (and (< path-first path-last) (< path-last path-first)))
(check-sat)
(pop)

; Root/edge reachability closure: visiting an arbitrary target after an
; already justified visit can only add a justified reachable node.
(declare-const root Bool)
(declare-const target-visited Bool)
(declare-const predecessor-visited Bool)
(declare-const follows-edge Bool)
(declare-const predecessor-reachable Bool)
(declare-const target-reachable Bool)
(define-fun visit-valid () Bool
  (and (=> root target-reachable)
       (=> target-visited target-reachable)
       (=> predecessor-visited predecessor-reachable)
       (=> (and predecessor-reachable follows-edge) target-reachable)))
(push)
(assert visit-valid)
(assert (or root target-visited (and predecessor-visited follows-edge)))
(assert (not target-reachable))
(check-sat)
(pop)

; Dependency row equality binds every target and its constraint, with
; zero representing an absent edge and positive values exact identities.
(define-sort Row () (Array Int Int))
(define-sort Graph () (Array Int Row))
(declare-const prior-graph Graph)
(declare-const chosen-node Int)
(declare-const receipt-row Row)
(declare-const witness-source Int)
(declare-const witness-target Int)
(define-fun after-graph () Graph (store prior-graph chosen-node receipt-row))
(define-fun prior-edge () Int (select (select prior-graph witness-source) witness-target))
(define-fun after-edge () Int (select (select after-graph witness-source) witness-target))
(push)
(assert (= receipt-row (select prior-graph chosen-node)))
(assert (distinct prior-edge after-edge))
(check-sat)
(pop)

; Positive controls: single incoming edge removal, nonlast removal, and
; unrelated zero count can occur. They are not ruled out by preconditions.
(push)
(assert (and degree-valid chosen-edge (= old-degree 1) (= new-degree 0)))
(check-sat)
(pop)

(push)
(assert (and degree-valid chosen-edge (= old-degree 2) (= new-degree 1)))
(check-sat)
(pop)

(push)
(assert (and degree-valid (not chosen-edge) (= old-degree 0) (= new-degree 0)))
(check-sat)
(pop)

; Earlier removed -> newly removed is an accepted edge with real ranks.
(push)
(assert (and rank-valid edge a-old b-chosen (= a-rank 0) (= next-rank 1)))
(assert (< a-post-rank b-post-rank))
(check-sat)
(pop)

; If the ready check is mistakenly removed, a remaining vertex can
; point into the newly removed set. The counterexample must be visible.
(push)
(assert (and (not a-old) (not a-chosen) (not b-old) b-chosen edge))
(assert (and (not a-post) b-post))
(check-sat)
(pop)

; A genuinely reachable child can be newly visited through an edge.
(push)
(assert (and visit-valid (not root) (not target-visited) predecessor-visited follows-edge))
(assert target-reachable)
(check-sat)
(pop)

; An independently supplied receipt with a changed target/range row can
; change that edge if its required equality check is omitted.
(push)
(assert (= witness-source chosen-node))
(assert (= prior-edge 1))
(assert (= after-edge 2))
(check-sat)
(pop)
