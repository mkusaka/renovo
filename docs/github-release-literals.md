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
remain unchanged. A future opt-in ordinary offline input must bind each
observed page to its resolved manager and package, retain source release
status and dates through selection, and use the existing plan/patch path.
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

Native comparison not yet performed.
