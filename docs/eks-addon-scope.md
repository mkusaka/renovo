# EKS addon release projection, pinned source boundary

Renovate revision `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.
This is a source-only reproduction with synthetic, process-local AWS SDK
responses, not an invocation of AWS, a real account, a cluster, or credentials.
The Node permission model, isolated home, sanitized environment and replaced
SDK sender/cache callback keep the replay local. No SDK client is constructed,
network or filesystem changes to any project are made.

## Source observations

`scripts/eks_addon_source_oracle.py` checks the pinned archive/source
before running actual `EksAddonsFilter`, `AwsEKSAddonDataSource.getReleases`,
the generic `lookupUpdates` path and the AWS EKS versioning API. The
independent expected projection and fixed captured JSON are both checked:

- 30 source filter/response profiles; 24 inert
  `DescribeAddonVersionsCommand` calls, six invalid parse cases with none.
  The SDK command receives `addonName`, optional `kubernetesVersion`, and
  `maxResults: 1`. Region and profile select a client but do not appear in
  the command input. Release cache key is the exact serialized filter, even
  changes in JSON whitespace; schema strips extra fields. String default
  is true only for the exact string `"true"`; false and other strings are
  false and do not restrict source output.
- Source default means any compatibility row has defaultVersion true,
  not necessarily the requested Kubernetes version's row. Source does not
  independently reconfirm cluster membership or addonName in the response,
  merge/paginate nextToken, or supply release timestamps. Fixtures demonstrate
  a foreign response, multiple addon rows, truncation token, missing
  compatibilities, missing version and no rows. These are source observations,
  not admissible proof of cluster compatibility or completeness.
- 20 actual lookup cases, 26 emitted candidates, 16 versioning API controls.
  Four numeric coordinates (major/minor/patch/eksbuild), optional v prefix;
  a higher build at the same first three coordinates is a patch update.
  Numeric equality ignores the v prefix and leading zero. JavaScript's
  integer-precision limit can collapse distinct build labels at/above 2^53.
  `supportsRanges=false` but inherited regex helper accepts some comparator
  values and resolves a range to a selected version; this is outside the
  exact-pin scope. Default major/non-major buckets, separate patch/minor, and
  latest-only are distinct. Missing exact current release falls back to
  literal valid current. When lookup current is exactly v + literal current,
  target literal loses the v prefix; when the current release itself had no
  v prefix, that preservation rule does not run. Source selected release and
  manifest value are therefore distinct.
- Five further synthetic response profiles independently confirm strict explicit
  region/cluster membership with consistent per-cluster default; eight actual
  strict lookups include exact patch-build, default selection, separate
  patch/minor, latest-only, source exact-current absence, default major-increment
  boundary 500/501 and v-prefix preservation.
- No built-in manager exists for the datasource; source documentation expects
  custom extraction. This probe does not establish custom manager coverage,
  file mutation, cluster/node/architecture/platform compatibility, install or
  any artifact approval.

Run:

```sh
python3 -B scripts/eks_addon_source_oracle.py RENOVATE_ROOT
```

## Native narrow implementation boundary

Existing legacy name-only registry adapter is not a scoped EKS review.
The independent, read-only exact pin lane binds the complete original
serialized filter, declared addon identity, explicit canonical region and
Kubernetes major.minor, supplied current literal, time and exact raw response
hash to a caller-attested observation. No credentials, profile selection,
cloud requests or executable route. It requires a single matching addon and an
explicit nontruncated response; reject incomplete, duplicate/aliased numeric
labels, leading zero or >2^53-1 fields, unrecognized raw version grammar and
other unsupported request options. It preserves raw source projection and its
different any-default/cluster semantics as diagnostics, but hold if the
response cannot independently support the scoped cluster or if default truth
for the requested cluster differs from source any-default selection. Do not
silently infer complete/compatible releases from labels alone. Exact literal
current and source-resolved current remain separate; lock/install/current
cluster state is not confirmed. With no source release timestamp, positive
minimum release age cannot be satisfied; freshness alone is not release age.
Only finite exact-pin candidate labels are previewed when all relevant
conditions are observed, with non-executable report and no manifest/SCM
authority. Actual SDK request/response provenance, architecture/platform
support, real cloud API and custom manager behavior remain distinct gates.

The independent native draft adds `inspect-eks-addon-scope`, with a strict
canonical subset of filter/response keys, explicit requested cluster and
region, exact four-coordinate bounded numeric ranking, source/default
projection and whole scoped hold. It reports no manifest/actual cluster/
artifact verification or execution. The exact production source and CLI tests now pass the complete official
workspace gate and fixed source/native comparator below; the source-only
observations above remain separately identified. It does not claim a real
AWS SDK response shape with arbitrary optional fields or a cloud API
authorization path.


## Actual verified combined native scope, 2026-12-31 UTC

Fixed official source fixture SHA-256
`3137f2d86ac4d4d12c3901a8746e11524d10377723cc8e3374a58e3851a8eaf4`,
native production source SHA-256
`98ee9527d5be0b3673ce6edb1a1874182de0ffeed22f8a30b877ef1f00897859`.
Actual fixed source/native replay: 30 source profiles, 20 actual source
lookup cases and 26 source candidates; **8 strict native lookup cases,
13 exact candidate labels, 28 negative and six scope-hold controls,
zero differences**. Strict region/cluster/default and build-only,
missing current, latest/split, 500/501 major-increment controls were
included. A source raw response containing foreign/multiple, malformed
or incomplete rows, pagination, ambiguous numeric alias/build, unbound
scope or unsupported filter is not promoted to trusted native evidence.
With missing cluster membership, contradictory scoped default or required
release timestamp, report remains held. The output explicitly sets
manifest, actual cluster, artifact and execution verification false.

The integrated candidate source tree
`44ae12f7fc8e39bacf1096f3ce242f670369d7eb2ca28d8e00fcf0ef2dcc7cd0`
also passed official Rust1.101.0 **1824/1824 Nextest, 34 documented
skips**, all-target/all-feature Clippy with warnings denied, and
**896/896 Python tests**. Immutable exact CLI executable SHA-256
`0ee421809d17295d7e50872cd7c84e37b3601fc5493034f6c53a36c05bb018b0`.
[Exact local validation record](recovery-evidence/current-combined-local-validation.json)
identifies the tested tree, compiler, command scope and result cut.
No claim of live cloud access, source trust or whole reference/hosted
acceptance is inferred from this finite local result.
