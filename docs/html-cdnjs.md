# Ordinary offline HTML/cdnjs declarations

## Source observation

The **HTML** manager looks up `d3-force` under the package key
`d3-force/d3-force.js`. These are not interchangeable. The pinned cdnjs
datasource requested library metadata, not the asset. Its fixture contains
37 version labels (including two prereleases), homepage and git repository.
The lookup normalized the source URL to `https://github.com/d3/d3-force`.
The existing npm HTML and JavaScript URL paths are different contracts.

Ran [the capture](../scripts/html_cdnjs_source.py) with Node 24.22.3 on
Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114` from
2027-01-01T16:39:06Z through 2027-01-01T16:39:14Z, exit 0. It checks the pinned Node
binary, checkout and upstream fixture/spec hashes before invoking the real
extractor, package-rule/lookup worker, cdnjs schema and adapter, and
`doAutoReplace` over disposable text. The clock, document text and policy
are controlled. HTTP was replaced by the complete upstream JSON response
in memory. Six literal edits and two unchanged documents; all eight fresh
scans produced no further change (16 metadata requests, zero digest calls).

| Case | Document | Asset rule | Before | After | Change |
| --- | --- | --- | --- | --- | --- |
| script-major | `index.html` | default | 2.1.1 | 3.0.0 | major |
| script-minor | `site/example.htm` | `<3.0.0` | 2.0.1 | 2.1.1 | minor |
| script-patch | `index.html` | `<3.0.0` | 2.1.0 | 2.1.1 | patch |
| script-document | `site/example.htm` | default | 2.1.1 | 3.0.0 | major |
| preload-major | `index.html` | default | 2.1.1 | 3.0.0 | major |
| preload-minor | `site/example.htm` | `<3.0.0` | 2.0.0 | 2.1.1 | minor |
| bounded-head | `site/example.htm` | `<3.0.0` | 2.1.1 | 2.1.1 | unchanged |
| script-head | `index.html` | default | 3.0.0 | 3.0.0 | unchanged |

The checked [source fixture](../fixtures/html-cdnjs.reference.json)
has SHA-256 `78ae908104aa935051d3373c83d97f36458b22fe2badf86d91f060d262d3b98d`.
The registry base was `https://api.cdnjs.com/`; the sole metadata
request shape was `https://api.cdnjs.com/libraries/d3-force?fields=homepage,repository,versions`.
Rules used the exact `matchPackageNames` key and `allowedVersions`.
Reproduce with the existing pinned checkout and Node binary:

```sh
python3 -B scripts/html_cdnjs_source.py --reference-root "$REFERENCE" \
  --node "$NODE" --verify fixtures/html-cdnjs.reference.json
```

No browser or page script ran; no registry or project was contacted. This
does not check asset existence, SRI, multiple owners, arbitrary markup,
JavaScript imports, network transport, lockfiles, publication or staging.

## Native comparison

[Independent CLI record](ordinary-reference-evidence/independent-815acc76-html-cdnjs.json)
SHA-256 `6d593bd33ef00249b4dcc21614bbb8fbef040f55aab2851c808200d80c864ba8`.

On the eight source documents the normal offline planner selected
the same six edits (three major, two minor, one patch) and two
unchanged declarations. All six resulting documents matched the
full text exactly; all eight fresh plans were empty. The CRLF
document kept `<title>2.1.1</title>` while the script URL advanced to
`3.0.0`. This example was also checked separately.

### Supplied observation

Use `plan` and `patch` with an ordinary offline snapshot containing
one complete static script or script preload, `releases: {}`, a
trusted Unix `time.now`, and `html_cdnjs: {observed_at, query, body}`.
`query` carries the exact packageName, registryUrl and url from the
source observation; `body` is the complete archived JSON object. The
declaration, asset and edit position are derived from the document.
The same editor validates dry runs and patches. It does not create
a checked branch patch or change general provider extraction.

The accepted config is strict JSON: `{}` or a single exact asset
selector with an exclusive stable SemVer upper bound. This path
does not infer a release date, use a local name as a registry key,
or broaden the source controls above. It supports a single lower-case
`.htm` or `.html` path, stable versioned JS asset and constrained literal
markup, not general HTML. No assertion is made for other catalogs.

Compare a local candidate to the pinned page and, optionally, use
the earlier binary for the unchanged wire formats:

```sh
python3 -B scripts/html_cdnjs_native.py --reference-root "$REFERENCE" \
  --binary "$BINARY" --legacy-binary "$PREVIOUS"
```

### Regression scope

On requests without the observation, old and new binaries agreed on
all 16 extraction/plan pairs for the eight documents, 12 further pairs
for jsDelivr and unpkg HTML plus the existing JavaScript import, and
one cdnjs inventory pair (all 37 labels including the prereleases).
This is old-wire stability, not source parity for the npm providers.

There were 1,360 further matching command pairs: 871 for npm and Deno,
396 for GitHub releases, Node, setup actions, asdf and PyPI and 93 for
Cargo sparse and its legacy formats. The total of 2,803 CLI invocations
includes the 22 supplied HTML commands, these retained controls and
the three-command CRLF example. No timing conclusion is drawn.

* Candidate `815acc76131b16953cef6303b1b6fae5b9a2a96e6e8bcd9bf9538624e1131877`,
  source tree `fc8db76fbc5296a4ae57fbaf27dd79933dd3585074fc47fafea689efe5dfc0c2`,
  debug CLI SHA-256 `ba15043db9797239fe31b6bb044f9e3ca5688c37a5a87497f780edbd852afbdc`,
  gzip SHA-256 `53c3de721c68f8e51104f414dabaa6fd3f7cf66a8194aa6bb182c85b55ff4799`.
* Baseline `ceda271061047cac120d04190caf2ec2bbf95252e49536090f2e8359fbbc3fb2`,
  source tree `b08095fc3d4b4b6fd59805b2d1ee36ee4abfc211679d5f47f3f2e9cd79f9f7ca`,
  release CLI SHA-256 `bc1349704cb60871e63474080d3d996770bd848c446157bd0988a2472c72fce7`,
  gzip SHA-256 `2f91725c4531dab19260d3d800f31b14bed3429cc4c586181a4a559731569583`.
* Both archives were restored and compared byte for byte. The
  candidate was rechecked after compiler cleanup. The native gate
  ran from 2027-01-01T17:03:18Z to 2027-01-01T17:13:00Z.

Stable Rust 1.101.0, mold, one build job, no debug symbols or
incremental compilation. Formatting, 93 selected tests in 15 suites
(none skipped) and strict all-target Clippy passed.

```sh
cargo fmt --all -- --check
CARGO_BUILD_JOBS=1 cargo nextest run --locked --offline --all-features \
  --test html_cdnjs --test registry_matrix --test crate_sparse \
  --test cargo_requirements --test planner_cargo_types \
  --test npm_packument --test pypi_project --test planner_current_age --test planner_python_types \
  --test planner_manager_age --test provider_matrix --test asdf_mixed_releases \
  --test actions_runtime_pages --test github_release_literals --test node_literal_index \
  --no-fail-fast --test-threads 4
CARGO_BUILD_JOBS=1 cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```
