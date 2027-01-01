# GitHub release metadata: ordinary literal planning

## Source comparison plan

Anchor: Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, Node
24.22.3 (pinned binary). See [source driver](../scripts/github_release_literal_source.py).
The first GraphQL node and the three draft/prerelease adapter controls
are from the upstream tests. All twelve manager release catalogs are
**synthetic**, not actual published versions. The starting files match the
upstream manager tests; no repository code or network requests are needed.

| Manager | Starting value | Upstream evidence sought |
| --- | --- | --- |
| terraform-version | `.terraform-version`, `12.0.0` | HashiCorp, `hashicorp/terraform`, leading v extraction |
| terragrunt-version | `.terragrunt-version`, `12.0.0` | HashiCorp, `gruntwork-io/terragrunt`, leading v extraction |
| scalafmt | `.scalafmt.conf`, `version = "3.8.0"` | SemVer, local name scalafmt / registry name scalameta/scalafmt |

The comparison supplies a single in-memory page to the actual GraphQL
fetcher. It requires the pinned release adapter, not a substituted
`getReleases` result. Each original extractor and `lookupUpdates` receives
a matching default manager configuration. The driver then calls the
upstream `doAutoReplace` worker and repeats extraction and lookup with
the unchanged page and a fresh memory cache.

All catalogs contain a higher unprefixed label and a draft. Controls
distinguish a normal patch, a numeric patch flagged as a prerelease,
an explicit `ignoreUnstable:false` opt-in, and a recent patch with a
three-day age plus thirty-minute buffer. The control clock is fixed at
2024-10-01T00:00:00Z. The replan checks **ready** updates separately
from pending checks; it must not erase the upstream pending record.

## Native boundary

The existing name-only inventory API and original snapshot inputs must
remain unchanged. The optional ordinary offline input binds each
observed page to its resolved manager and package, retains source release
status and dates through selection, and uses the existing plan/patch path.
A separate preview or a prefiltered fixture is not evidence of support.
No new provider, transport, token, API, stage or publication permission.
General GitHub tag enrichment, arbitrary ranges, aliases and remote
pagination are outside this comparison.

## Pinned upstream results

The [captured observations](../fixtures/github-release-literals.reference.json)
(SHA-256 `45681d84aa11fba8bffaae5be9985774e1540648ee38fc69810ffbd21f6ecbd9`)
come from `1213625a3be6dc755ef5bbbfd93b701564c4f3bba33db4c26fbc9f261e4ff882`
on 2027-01-01T01:39:53Z–01:39:59Z. The Node executable SHA-256 is
`a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01`.
Run the exact source verification with:

```sh
python3 -B scripts/github_release_literal_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/github-release-literals.reference.json
```

The initial driver `1da3f73b` reached the literal updater then failed:
`doAutoReplace` writes its temporary file before confirming the extraction.
The corrected comparison gives Node write access only to its own new
temporary directory. It supplies the three fixture paths there and
compares every on-disk edit with the returned string. No other write or
network access is part of the source run. It used 25 in-memory responses:
one original fixture plus two lookups for each synthetic scenario.

| Synthetic use of the same patch labels | Terraform / Terragrunt | Scalafmt | Later ready updates |
| --- | --- | --- | --- |
| Ordinary stable patch | 12.0.2 | 3.8.2 | None |
| Patch 2 marked as prerelease by the source | 12.0.1 | 3.8.1 | None |
| Same source, `ignoreUnstable:false` | 12.0.2 | 3.8.2 | None |
| Patch 2 only one day old | 12.0.1 | 3.8.1 | None; patch 2 pending |

All twelve replays retained the source-emitted label and exact bytes.
In the three age profiles, the initial update carries patch 2 in
`pendingVersions`. Its replan produces only patch 2, marked
`pendingChecks:true`. This is not the same as the absence of a newer
release. The upstream datasource retained the unprefixed patch 4 but
the managers' `extractVersion` excluded it; draft patch 3 was absent from
the datasource results before selection.

## Supplying release pages

Use the usual offline `renovo plan` and `renovo patch GROUP` commands with
the **same** JSON input. For example, the following complete synthetic
catalog distinguishes a numeric prerelease from the preceding ready patch:

```json
{
  "files": {".terraform-version": "12.0.0\n"},
  "config": "{}",
  "time": {"now": 1727740800},
  "releases": {},
  "github_release_pages": {
    "github-releases:hashicorp/terraform": {
      "observed_at": 1727740800,
      "query": {"packageName": "hashicorp/terraform", "cursor": null, "count": 100},
      "payload": {
        "pageInfo": {"hasNextPage": false, "endCursor": null},
        "nodes": [
          {"version":"v12.0.2","releaseTimestamp":"2024-09-26T00:00:00Z","isDraft":false,"isPrerelease":true,"url":"https://example.com","id":125,"name":null,"description":null},
          {"version":"v12.0.1","releaseTimestamp":"2024-09-25T00:00:00Z","isDraft":false,"isPrerelease":false,"url":"https://example.com","id":124,"name":null,"description":null},
          {"version":"v12.0.0","releaseTimestamp":"2024-09-24T00:00:00Z","isDraft":false,"isPrerelease":false,"url":"https://example.com","id":123,"name":null,"description":null}
        ]
      }
    }
  }
}
```

The wrapper contains the caller's observation time, package query and
terminal-page statement, not proof of API freshness or completeness. The
upstream mock supplies the nodes; its response omits pagination fields.
Times are Unix seconds (UTC); published dates use UTC midnight or whole
seconds ending in `Z` or `.000Z`. A page must start at a null cursor,
declare no next page, and contain at most the requested 1–100 nodes.
Drafts and unprefixed labels do not enter this manager projection.
Retained labels must be unique, dated, `v`-prefixed canonical numeric
triples within JS safe integers, including the declaration's current pin.
This deliberately narrower intersection of HashiCorp and SemVer does
not model textual prerelease suffixes, ranges or the broader tag universe.

These literal files use the three exact owner/manager pairs above.
The same envelope also accepts [three setup action runtime inputs](actions-runtime-pages.md)
with a separate tag grammar. At most one page per package is admitted.
Do not repeat its key in `releases`, `time.published` or `sources`.
The source URL is derived from the owner, not from a release link.
Unrelated legacy entries may share the same snapshot. An overlapping
consumer such as an asdf pin for the same package is not supported.
Use a single quoted, unambiguous Scalafmt version and do not select it
by a local-name rule: the command exposes the registry package name.
The GitHub flag is applied **after** manager/rule selection, not by
removing the release from the input. A configured age gets the upstream
30-minute default buffer unless overridden; explicit null still clears
it. The existing CLI reports ready updates, not pending UI details.

The [ordinary tests](../tests/github_release_literals.rs) and
[standalone comparator](../scripts/github_release_literal_native.py)
exercise the same paths. The previous CLI receives only old-format inputs:

```sh
python3 -B scripts/github_release_literal_native.py \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS_RENOVO"
```

## Independent native comparison

* Candidate: `c130377da5f88506ee2bfdea6027cc966b1d0a163021ee5a861e88d926e4d48d`, source tree `1111e5d0bff777a55b130ddf02412cbe81fb6f01b4afcd027be90aaf4adc7531`,
  Rust 1.101.0 stable, offline, Linux x86-64, mold 3.1.0, debug symbols
  and incremental compilation disabled, 2 build jobs. Candidate CLI SHA-256
  `6f767f3078568b86b541d820596bfb3b234534364e893951fd074a723b2b6f2b`.
* Legacy comparison: original label-only requests were sent to a separate
  release build `a909f99599c663001f16a7e5a1fc143ffb762968bf5a3336a53f4e55c495f092`
  (CLI SHA-256
  `6c060d930c84f0ca84327b0fd1f857fd823857226e81abf0e4bb4ddc5cca4041`).
  This is not the immediate parent. Compared with the implementation
  base `24cbd250`, the unrelated changes are NuGet graph commands and
  stop-updating lifecycle support, not registry, provider, planner, input
  or original plan/patch code. This is an old-input regression comparison,
  not a throughput or whole-release equivalence claim.
* Actual window: 2027-01-01 02:03:48 to 02:07:05 UTC.
  Nextest 0.9.155 passed 21/21 tests across 5 binaries with none skipped. Formatting and strict all-target Clippy passed.
  [Raw CLI results](ordinary-reference-evidence/independent-c130377d-github-release-literals.json),
  SHA-256 `c89a2ff345c5b0946131ca9e5e40cf79ea7ace7d5c771ce25a7a74b6ad54cc53`.

All 12 page-based cases matched the upstream ready update and
the edited file byte for byte. Re-extraction yielded no further ready
groups. The source still had a pending update in the three age controls;
a pending user interface was not compared. Twelve previous-format plan,
patch and replan cycles were also run against **both** CLIs: all 36
pairs of stdout byte strings matched. The source flag mattered: where
the numeric second patch was marked as a prerelease the new page input
selected patch 1, whereas the unchanged label-only input selected patch 2
in all three managers. Explicitly opting in restored patch 2.

The independent comparator ran from 02:05:45Z to 02:05:46Z (36 new
commands plus 72 legacy commands). Separately, three commands on the
JSON example above yielded `12.0.1\n` and an empty replan. Six focused
tests also exercised a 40-release index, effective rule overrides, the
half-hour boundary, simultaneous pages with an unrelated legacy file,
date-only UTC input, partial pages and unsupported consumers. The other
15 checks covered the provider matrix, the unchanged Julia UTC decoder,
manager-age policies and past catalog comparisons.

```sh
cargo fmt --all -- --check
cargo nextest run --locked --offline --all-features \
  --test github_release_literals --test provider_matrix --test julia_review \
  --test planner_releases --test planner_manager_age \
  --no-fail-fast --test-threads 4
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
```

This comparison covers ready version selection, precise offline edits
and fresh lookup. It neither authenticates a real release nor verifies
complete GitHub history, pending UI, branch behavior, runtime installation
or external transport. No GitHub API call or remote operation was needed.
