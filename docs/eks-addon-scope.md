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

## Native design boundary (not yet implemented)

Existing legacy name-only registry adapter is not a scoped EKS review.
An independent, read-only exact pin lane should bind the complete original
serialized filter, declared addon identity, explicit canonical region and
Kubernetes major.minor, supplied current literal, time and exact raw response
hash to a caller-attested observation. No credentials, profile selection,
cloud requests or executable route. Require a single matching addon and an
explicit nontruncated response; reject incomplete, duplicate/aliased numeric
labels, leading zero or >2^53-1 fields, unrecognized raw version grammar and
other unsupported request options. Preserve raw source projection and its
different any-default/cluster semantics as diagnostics, but hold if the
response cannot independently support the scoped cluster or if default truth
for the requested cluster differs from source any-default selection. Do not
silently infer complete/compatible releases from labels alone. Exact literal
current and source-resolved current remain separate; lock/install/current
cluster state is not confirmed. With no source release timestamp, positive
minimum release age cannot be satisfied; freshness alone is not release age.
Only finite exact-pin candidate labels may be previewed when all relevant
conditions are observed, with non-executable report and no manifest/SCM
authority. Actual SDK request/response provenance, architecture/platform
support, real cloud API and custom manager behavior remain distinct gates.

The independent native draft adds `inspect-eks-addon-scope`, with a strict
canonical subset of filter/response keys, explicit requested cluster and
region, exact four-coordinate bounded numeric ranking, source/default
projection and whole scoped hold. It reports no manifest/actual cluster/
artifact verification or execution. The draft and its CLI tests remain
**unbuilt/unverified** until a separate official native test and fixed
source/native comparator run succeeds; the source-only observations
above are already independently replayed. It does not claim a real
AWS SDK response shape with arbitrary optional fields or a cloud API
authorization path.
