# Original ordinary npm release metadata and current-resolution boundary

Fixed source `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`; source-only
release candidate comparison, not actual registry history or completed
native metadata support. The original ESLint 793-rule and Pi 796-rule
config/manifest/lock bytes plus exact public current-version/source URL
metadata are checked. The raw release response, tag, deprecation and
stability flags are finite synthetic inputs. No external request, package
execution, artifact mutation, provider or merge occurs.

```sh
python3 -B scripts/ordinary_release_metadata_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json
```

All **19** original ordinary direct npm declarations (14 ESLint, five Pi)
are present. The extracted current lock identity is not the same as the
raw lookup current. Three ordinary ESLint production declarations resolve
with `bump`; the sixteen dev declarations use `pin`. One Pi declaration
(`@types/node`) uses the source's actual Node versioning; the other 18
use npm. The source applies `respectLatest=true`, `ignoreDeprecated=true`,
`ignoreUnstable=true`, and `maxMajorIncrement=500` for all of these exact
original identities, with no effective `allowedVersions` or `followTag`
rule. The source fallback is not an implicit setting in the existing
native finite supplied-label mode.

The oracle calls actual source full lookup and independently observes
post-datasource raw rows, `resolveCurrentVersion`, `filterVersions` and
final lookup proposals. An independent numeric SemVer/control-domain model
checks every raw current resolution and filtered candidate; the synthetic
prerelease domain contains only `-alpha.1` and the fixed Node case knows
its relevant 26 LTS / 27 not-yet-LTS boundary. The source's raw metadata
pre-filter timestamp/abandonment computation is a different stage.

| Synthetic source response | Raw rows | Filtered candidates | Raw-current disagreements with actual lock | Final lookup proposals |
|---|---:|---:|---:|---:|
| Baseline observed current | 76 | 56 | 0 | 43 |
| Lower `latest` tag | 76 | 19 | 0 | 23 |
| `latest` older than raw current | 95 | 56 | 0 | 43 |
| Explicit observed absence of `latest` | 76 | 56 | 0 | 43 |
| Current release absent | 57 | 53 | 3 | 43 |
| Newer deprecated target, clean current | 76 | 19 | 0 | 25 |
| Current deprecated | 76 | 9 | 16 | 20 |
| Deprecated targets with current release absent | 57 | 9 | 16 | 20 |
| All versions deprecated | 76 | 56 | 0 | 43 |
| Explicitly unstable newer target | 76 | 19 | 0 | 25 |
| Explicitly unstable current | 95 | 39 | 0 | 41 |
| Prerelease-only newer candidates | 76 | 0 | 0 | 14 |
| Current-to-target major increment 500 / 501 | 76 | 37 | 0 | 41 |
| **Total** | **988** | **428** | **35** | **424** |

**247** actual source lookups and independent raw-filter comparisons match
the fixed control model. The latest bound only applies when raw current
is at or below the supplied latest tag; an older tag does not itself
prove the response is stale. The deprecation gate is conditional on an
observed non-deprecated raw-current release. An absent or deprecated
current may change raw resolution **before** the deprecation filter. For
example with current absent the three `bump` source declarations resolve
from their observed lock to the next patch; with current deprecated or
absent and deprecated targets, 16 declarations have a differing raw
lookup current each. Even though the original manifest and old graph are
verified, blindly calculating newer kinds from actual lock would not
reproduce the source. Pin/replace and no-op stripping remain independent
from filtering. Explicitly unstable `isStable=false` metadata changes
candidate selection even on a canonical SemVer label. Node's actual
LTS-based stable test also matters; *raw* timestamp derivation does not use
that test. A default maximum major increment of 500 admits that boundary
and excludes 501; it is calculated against the source lookup current.

## Next native composition boundary

Do not substitute raw registry-response labels for the existing finite
supplied-label composite. Keeping the old mode intact, add an explicit
observed-source release-catalog mode on the same `ReviewBasis`, with
independent response observation time and separately trusted freshness
limit, explicit latest tag state (`present` or observed absent, never
unobserved as absent), and explicit per-release optional source deprecation
and stability fields (`null` can mean source field absent only in a
fully supplied observed response). An omitted observation, malformed or
stale response, unknown effective filter policy or unsupported label
order must hold and cannot become empty complete membership. Distinguish
lagging latest tag from actual response age. The ordered raw-current
resolution must be checked against the actual installed/literal identity;
if it differs, report the discrepancy and keep it out of ordinary
selection/merge intent rather than silently relabeling the candidate.
A separate raw pin/replace review can refine that hold. Source filter
admission occurs before ordinary bucket/age/group selection and the
resulting source-bound candidate identity must include input observation
and policy fingerprints. Reuse existing pure branch and age logic, keep
unsupported range/runtime/policy cases as holds, and never make an
artifact/provider/authority claim from source candidate filtering alone.

## Reusing the existing ordinary selection backend without changing its contract

An independent read-only diagnostic used the previously verified old
native CLI (metadata-stage binary `f63ff1bcc67b6d28a9b99ef36560995260788be426b6d8bc719930e130deda3a`).
For the three original `bump` and two exact dev manifest declarations, raw
current equals actual lock in these three controls. The old supplied-label
mode receives either raw labels without their metadata (deliberate misuse
of its scope) or the source's **already filtered**, observed finite label
list. The latter is only a handoff diagnostic, not implemented metadata
filtering or authenticated source input.

```sh
python3 -B scripts/ordinary_release_metadata_legacy_boundary.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json --binary OLD_RENOVO
```

| Control | Source selected | Old already-prefiltered selected | Old raw-label selected | Raw-label selection symmetric difference |
|---|---:|---:|---:|---:|
| Lower latest | 5 | 5 | 10 | 15 |
| Deprecated targets, clean current | 5 | 5 | 10 | 5 |
| Explicit unstable targets | 5 | 5 | 10 | 5 |

In all cases the source's known candidate selections exactly match the old
backend when finite labels have already been filtered and its older current
conditions hold. The old raw-label selections are intentionally different;
the old mode does not claim to interpret these metadata fields. Both old
reports remain incomplete for the full original profiles because other
actual dev declarations require distinct raw pin/replace handling. This
establishes a concrete integration route (metadata filter and raw current
check, then existing candidate/branch backend) without overstating current
native behavior or treating a prefiltered synthetic list as actual registry
provenance.

## Verified native opt-in source-catalog mode

The existing `inspect-best-practices-composite` entry point now has an
optional **explicit** `source_catalog` review object. With that object
omitted, the old supplied-label schema and observation/trusted fingerprints
are unchanged; it is not implicitly a raw-registry mode. The new object is
an additional observed-catalog and independent freshness context for the
same base/config/manifest/lock/ordered rules/group-catalog `ReviewBasis`:

```text
source_catalog: {
  observed: {
    basis,
    declarations: [{ dep_type, dep_name, current_version,
      source: {status:"observed",url:"https://..."},
      response: {status:"observed",observed_at,
        latest:{status:"present",version:"1.2.3"},
        raw_releases:[{version,published,deprecated,source_stable}]
      }
    }]
  },
  trusted: {basis, max_response_age_seconds}
}
```

`response.status="unobserved"` and `latest.status="unobserved"` are
explicit holds; `latest.status="observed_absent"` means the finite source
response is observed and no latest tag was present. `deprecated` and
`source_stable` must be explicit boolean or null (observed field absent,
not unknown); release publication time is an explicit whole UTC second or
null. The observed finite response time and trusted maximum age use the
same supplied `now` clock; age equality is fresh, future or stale responses
and empty raw catalogs are held. The old per-declaration stable release
labels in `observed` must equal **all** canonical stable raw rows and
publication times from this evidence, not a caller-selected filtered list.
Raw source release order is preserved and duplicate labels refused. The
scope accepts canonical ASCII stable or prerelease SemVer without build
metadata and numeric components within exact JavaScript integer bounds;
unsupported labels remain a hold, not silent candidate omission.

First recheck full original pre-lookup policy without source URL and
post-source rule policy with the explicitly supplied source. The reviewed
fixed defaults/strategy/versioning must agree; unresolved candidate effect
or unexpected selection policy holds. Raw source current uses the
non-deprecated-first `resolveCurrentVersion` rules (sole satisfying
release before latest cap, pin fallback to verified actual lock, bump
minimum, replace maximum). The old actual manifest and graph current still
bind all ordinary update identities. The source filter reports raw lookup
current, its presence/deprecation/stability, and every raw candidate's
pre-age filter reason. Distinct raw-current conflicts and admitted
prerelease candidates outside the old stable grouping domain hold the
ordinary path while retaining the source filter evidence. Node raw stable
classification uses the pinned LTS schedule plus explicit release
stability, but its unmodeled ordinary candidate versioning is not promoted
into an executable group. A known absent raw-current release can enter
ordinary selection only when independent source resolution matches the
verified actual lock/literal. Age, range, bucket, existing group/branch
identity and independent merge intent still run only on source-admitted
canonical stable labels. A new source observation/freshness hash contributes
to group identity; partial source evidence and old out-of-scope workflows
keep group completeness/merge preview held. This remains read-only; actual
registry provenance, full config, artifacts and execution are false.

```sh
python3 -B scripts/ordinary_release_metadata_native_oracle.py RENOVATE_ROOT PUBLIC_CORPUS --sources fixtures/best-practices-audit/public-npm-current-sources.reference.json --binary NEW_RENOVO --old-binary OLD_RENOVO
```

The native comparator is prepared for 247 source current/filter decisions,
428 admitted source labels, 35 raw-current conflicts, one admitted
prerelease scope hold, and an expected 87 selected ordinary manifest
members in the source-agreeing bump/exact subset. It also checks 28
negative/identity/freshness controls, source-vs-old mode identity separation
and six exact old-mode CLI output checks, using the previously verified old
binary when supplied. The pure production source
`composite/release_metadata/condition.rs` SHA-256
`5b41ad167d2d4fb0ecc519fc200f471b6b5c3739a8091aac6167a83f8d4b2e76`
passed direct standalone concrete testing (2/2); formal checks remain
separate.

Exact isolated C-only Ohm verification passed **604/604** selected
Nextest tests (+13 environment skips) and targeted all-feature Clippy
`-D warnings`. The new exact native source/catalog oracle matched all
**247 raw-current/filter decisions, 428 admitted raw labels, 35 raw-current
conflict holds, one admitted prerelease hold, 87 supported ordinary
manifest selections, 28 negative/freshness/identity controls, and six
old-mode exact CLI byte comparisons**. There were 26 distinct bound
source observation identities across the two-profile matrix. Production
module SHA-256
`f9997a9899df9ad72ff76fb872d98696f8a40ad4e743d1c12ad0f031045f7413`;
new CLI SHA-256
`2329892407db3eae8bff2cff6ede90cb8613e12b551e9d712a9594fa51849747`.
The same exact CLI independently passed the existing ordinary patch/mixed
nonmajor/major/combined, raw pin, maintenance, replacement, Pi Actions
and original raw timestamp/abandonment source/native replays (all zero
differences in their prior scopes). This verified a new finite source
catalog feature without altering the old finite-label contract; it does
not verify a live registry response or any actual artifact or runtime.
