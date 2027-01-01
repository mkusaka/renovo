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

No browser, script, remote registry or supplied project was executed. This
does not check asset existence, SRI, multiple owners, arbitrary markup,
JavaScript imports, network transport, lockfiles, publication or staging.

Native HTML verification is pending.
