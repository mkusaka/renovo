# AC09 ordinary Cargo finite transitive topology replacement

Existing ordinary Cargo actual source/native direct+transitive paired mode
preserves graph topology (same selected child identity). A materially
different dependency upgrade can remove an old transitive package and add a
new one. Independent source scope uses the same fixed offline Cargo/Rustc
1.101.0 binary hashes, deterministic inert directory-source archive recipe,
unchanged isolated network preflight, fresh private HOME/CARGO_HOME and no
package build/test/run/install/network. No new dependency or environment.

Parent bare 1.0.0→1.1.0 now has exact old child fixture-child1.0.0 versus
replacement fixture-replacement1.1.0. Root retains exact-pinned independent
fixture-keep1.0.0; each child and keep are leaves. Five complete archive tuples.
Capture actual original and new canonical Cargo.lock v4, four selected package
rows in each, exact graph root→parent/keep, parent→old child or replacement,
old row removed/new added; metadata and each checksum independently checked.
Stale locked manifest/lock must reject without changes, target repeat exact.
No arbitrary graph generalization or native proposal before actual source
observation. Existing graph-preserving source and typed routes unchanged,
explicit new --topology source flag; default result remains unchanged.
Unknown/unsupported output holds; no altered environment or fallback.
Source-only; actual fixed SDK not yet executed, next allocated short slot.
