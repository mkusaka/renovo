# Supplied release pages for setup action runtime pins

The [existing runtime comparison](../scripts/actions_runtime_oracle.py)
checks extraction and version rendering for GitHub Actions. It does not
pass a GitHub release page through the source lookup and replacement
worker. The [additional comparison](../scripts/actions_runtime_pages_source.py)
covers **one manager** and three distinct `uses-with` inputs. It tests a
runtime update while keeping the sibling `uses` tag, quotes, spacing and
trailing comment unchanged.

| Step | Runtime field | Package / versioning | Synthetic starting pin |
| --- | --- | --- | --- |
| actions/setup-node@v5 | node-version | actions/node-versions / node | 20.0.0 |
| actions/setup-go@v5 | go-version | actions/go-versions / npm | 1.23.1 |
| actions/setup-python@v5 | python-version | actions/python-versions / npm | 3.11.4 |

## Original source comparison

The workflow shape comes from the existing offline comparison. The
GitHub GraphQL record shape and the extractor rules come from the pinned
Renovate source. **All release trains and their dates are synthetic**,
not a catalog of published versions. The clock is 2024-10-01 00:00 UTC.

Each train contains a current pin, a plain next patch, a newer release
with **two decimal builds**, a draft and two labels outside the source
extractor grammar. The builds normalize to the same numeric triple. The
first one has a later date. Its build number is lower for Node and higher
for Go and Python. The second one is unflagged and old enough to pass the
age rule. Selecting by suffix or applying age and stability filters before
the source's duplicate removal could therefore choose a different update.

Four cases per input exercise stable selection, a
source prerelease flag on the newer build, explicit acceptance of that
flag, and the same build still within a three-day age plus a thirty-minute
buffer. The transport supplies an in-memory first and final page. The
worker must re-extract both the action and runtime before and after a
single input change, while only the runtime is looked up. A missing
Actions lockfile is held constant. The source-side `doAutoReplace`
edit is checked against the file in its own disposable directory.

No action is run. This does not check the release history or update of
the action tag itself, the presence of a runtime in a published catalog,
general YAML interpretation, lockfile-managed digests, runtime installation,
publication or a real service connection.

### Observed source output

[Fixture and observations](../fixtures/actions-runtime-pages.reference.json)
SHA-256 `72809ef793dc3e7d6eac2f6742038d9b3311a8ba85a67d45b88699bb67eb79d1`.
Driver `f9c3a11799f155fbd42b4b6d7abd5fb06518dab104bd4b4fe1641707ce95bbac` ran on
2027-01-01 at 03:12:24–03:12:31 UTC using pinned Renovate
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and Node 24.22.3.
All 12 original lookup/edit/replan cases passed, using 24 in-memory
release pages. The original worker changed the runtime pin only.
The `@v5` action, surrounding quotes and comment were retained in every
edited file. Nothing executed the YAML.

| Runtime | Stable or prereleases allowed | Source prerelease excluded | First build too recent |
| --- | --- | --- | --- |
| Node | 20.0.2 | 20.0.1 | 20.0.1, then 20.0.2 pending |
| Go | 1.23.3 | 1.23.2 | 1.23.2, then 1.23.3 pending |
| Python | 3.11.6 | 3.11.5 | 3.11.5, then 3.11.6 pending |

The order matters. The first Node build was `20.0.2-1`, followed by
`20.0.2-2`. The first Go and Python builds instead had larger suffixes
than their siblings. All three used the **first** build's status and
publication time after stripping the suffix. Even a later unflagged,
older copy did not overrule that status. The three age cases left
exactly one pending update each; all 12 fresh lookups had zero ready
updates. This matches the pinned datasource's extraction, stable version
sort and duplicate removal before the worker filters updates.

```sh
python3 -B scripts/actions_runtime_pages_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/actions-runtime-pages.reference.json
```

## Ordinary offline input

Use `renovo plan` and `renovo patch GROUP` on the same snapshot. In this
example `20.0.2-1` arrived first and is flagged as a prerelease, so the
ready update should be **20.0.1**, not the older rebuild of 20.0.2.
The explicit loose mode applies only to the separate one-part tag.

```json
{
  "files": {".github/workflows/runtime.yml":"jobs:\n  test:\n    steps:\n      - uses: actions/setup-node@v5\n        with:\n          node-version: '20.0.0' # retain\n"},
  "config": "{packageRules:[{matchDatasources:['github-tags'],versioning:'loose'}]}",
  "time": {"now": 1727740800},
  "releases": {"github-tags:actions/setup-node":["v5"]},
  "github_release_pages": {
    "github-releases:actions/node-versions": {
      "observed_at": 1727740800,
      "query": {"packageName":"actions/node-versions","cursor":null,"count":100},
      "payload": {
        "pageInfo": {"hasNextPage":false,"endCursor":null},
        "nodes": [
          {"version":"20.0.2-1","releaseTimestamp":"2024-09-26T00:00:00Z","isDraft":false,"isPrerelease":true,"url":"https://example.com","id":300,"name":null,"description":null},
          {"version":"20.0.2-2","releaseTimestamp":"2024-09-25T00:00:00Z","isDraft":false,"isPrerelease":false,"url":"https://example.com","id":299,"name":null,"description":null},
          {"version":"20.0.1","releaseTimestamp":"2024-09-25T00:00:00Z","isDraft":false,"isPrerelease":false,"url":"https://example.com","id":298,"name":null,"description":null},
          {"version":"20.0.0","releaseTimestamp":"2024-09-24T00:00:00Z","isDraft":false,"isPrerelease":false,"url":"https://example.com","id":297,"name":null,"description":null}
        ]
      }
    }
  }
}
```

The [supplied page envelope](github-release-literals.md) is unchanged.
For these setup inputs, distinct raw labels must be unprefixed exact
numeric triples, optionally followed by a decimal build number. Drafts
and other tag spellings do not participate. Among different builds of
one normalized version, the first one supplies both the timestamp and
the stability flag. Do not pre-sort the original page by build number.
Setup Node also checks the pinned Node UTC schedule.

The setup action's tag must be separately observed in `releases`. Only
literal pins under `.github/workflows/` are covered. Managed Actions locks,
unobserved current values, incomplete tags, ambiguous occurrences, partial
runtime pins and local-name selectors are outside this path. The 30-minute
default for an active release-age check belongs to the supplied package,
not to other tags in the same workflow. An explicit zero or null clears
the default. Label-only inputs keep the existing precision and age rules.

The [integration checks](../tests/actions_runtime_pages.rs) and
[standalone comparison](../scripts/actions_runtime_pages_native.py)
exercise the normal commands, not a separate preview.

```sh
python3 -B scripts/actions_runtime_pages_native.py \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS_RENOVO"
```

Native comparison is pending.
