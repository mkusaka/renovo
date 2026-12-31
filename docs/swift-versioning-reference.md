# Pinned Swift versioning source audit

The finite lookup comparison is separate from the reviewed exact
`Package.resolved` preview and does not enable new native modes.

```sh
python3 -B scripts/swift_versioning_reference.py /trusted/pinned-renovate \
  --legacy-binary target/release/renovo
```

The source probe verifies the pinned reference archive and uses the actual
Swift extractor, versioning and repository lookup worker with a synthetic,
fully supplied tag list. The GitHub-tags lookup is stubbed; no external
lookup, SwiftPM worker, manifest execution, package or publication
participates.

The actual 20 combinations of five literal declaration forms and four
range strategies returned the expected finite outcomes:

| Current form | `auto` or `bump` | `widen` or `replace` |
|---|---|---|
| `exact: "1.2.3"` | `1.4.0`, `2.0.0` | Same |
| `.exact("1.2.3")` | `1.4.0`, `2.0.0` | Same |
| `from: "1.2.3"` | `from: "1.4.0"`, `from: "2.0.0"` | Only `from: "2.0.0"` |
| `"1.2.3"..<"1.4.0"` | Only `"1.2.3"..<"2.0.0"` | Same |
| `from: "0.2.3"` | `from: "0.3.0"`, `from: "1.0.0"` | Only `from: "1.0.0"` |

The original lookup releases for the first four rows were `v1.2.3`,
`v1.2.4`, `v1.3.0`, `v1.4.0`, `v2.0.0`; the source lookup's
`newVersion` preserves the observed tag while the Swift replacement
`newValue` removes the optional v prefix. The zero-major row used
`0.2.3`, `0.2.4`, `0.3.0`, `1.0.0`. These are literal finite
controls, not a claim of all Swift range semantics.

The previous native binary SHA-256
`2d872cddd54821e30c6965fe7249f7a1f8b5b8ea9b488b462cb28bc4cdd61c1e`
returned three equivalent default numeric options for the currently
recognized `exact:`, `from:` and zero-major `from:` forms, and held
the 12 explicit range-strategy requests for these forms. The
`.exact(...)` and bounded range form yielded zero extracted
dependencies in that legacy scope. Thus a future explicit Swift mode
must preserve the full constraint expression, distinguish declaration
forms and strategy-specific outcomes, and bind actual release tag versus
replacement text. It must not mark the previous literal numeric default
comparison as complete Swift support or weaken the ordinary lock guard.

At coexisting exact preview and Go local-branch source `4a1c4ccf`, the
actual pinned 20-case source replay and three default semantic native
observations, twelve explicit strategy holds and two unmodeled forms
were repeated without change using native binary SHA-256
`cc1406a608cabece2ea767537626ac31bf7552c8ba02ad9e032021234feab475`.
The new exact artifact preview does not broaden ordinary Swift
versioning support.
