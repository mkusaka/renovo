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

Source preparation only. No actual or native parity result yet.
