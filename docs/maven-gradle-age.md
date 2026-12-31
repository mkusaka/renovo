# Maven and Gradle release age, observed metadata and old responses

The pinned Renovate comparison is independent of the public npm corpus
and does not contact a registry or a hosted Renovate service. It executes
Maven POM extraction, Gradle full catalog extraction and Gradle wrapper
extraction, Maven datasource `getReleases` and `postprocessRelease`,
Gradle-version datasource parsing, update-type policy resolution,
`filterVersions`, and `checkMinimumReleaseAge` in the pinned source.
Strictly intercepted synthetic HTTP responses supply Maven metadata XML
and versioned POM Last-Modified headers, and Gradle-version JSON buildTime.
Unexpected mock requests fail. The native side executes the actual
`releases-for`, `releases-for-plan`, and `plan` CLI commands.

At fixed 2027-01-01T00:00:00Z, a 90-second minimum age and 10-second
buffer mean a release at 99 seconds is still pending; exactly 100 and
101 seconds are eligible. A candidate with no release timestamp,
or with a future timestamp, is held. The same version list with a
deliberately older Maven metadata lastUpdated/HTTP Last-Modified
(or Gradle response header) yields the same candidate release ages:
Maven takes the timestamp from each versioned POM response, Gradle-version
from its own buildTime. An older response whose body lacks the candidate
yields no update, not an invented timestamp or inferred missing release.
The two managers sharing one Maven datasource identity share the
explicit per-version observation; the native warning set deduplicates their
missing-timestamp diagnostic.

The native version decoders expose version names. The planner consumes
those names and a separate trusted `TimeContext.published` map, here
sourced from the pinned actual datasource results and independently
checked against the synthetic dates. This does **not** claim that the
native planner authenticates a Maven HTTP header, independently
implements upstream transport/cache TTLs, knows the age of a fetched
response, or guarantees that a stale response's release list is complete.
These freshness/transport boundaries and any hosted-service behavior are
outside this fixed offline comparison.

Evidence: against Renovate pin
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114` and native actual CLI
implementation tree
`7bf4daa525a8bc663031e5d7fda1360f8b6d2a49a737beb3553350d7755109e8`,
ten fixed synthetic scenarios, 30 candidate decisions and 40 decoder CLI
comparisons succeeded with zero differences and zero external requests.
The independent comparison is included in `scripts/verify_reference.sh`
even when the optional public-corpus tests are not requested.
