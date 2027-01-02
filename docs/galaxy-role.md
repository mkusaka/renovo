# Ansible Galaxy V1: three public role identities

The [pinned source comparison](../scripts/galaxy_role_source.py) reads
two complete historical V1 pages. They are supplied in memory, not
retrieved from a registry. Each synthetic `requirements.yml` has one
direct `roles` entry with `name` and a quoted numeric `version`.
The real Ansible Galaxy manager, V1 schema, datasource and ordinary
lookup run first, followed by the literal edit if eligible and a
second scan. The only writable file in the worker is its disposable
manifest. No role installation, Ansible command, project code,
collection, lock or remote operation is involved.

The two original JSON files under
`lib/modules/datasource/galaxy/__fixtures__/` are pinned separately:

| File | Bytes | SHA-256 |
|---|---:|---|
| `timezone.json` | 2,970 | `a5c621d490dfd56fa67c1f6376b0ae8fd7204de491ae3721d18173f4794a221d` |
| `datadog.json` | 4,177 | `d2628506734b27151e658e2edb07d58e4b2f1d489b81092c0af3eb87f6bf055f` |

## Observed source decisions

[Full observations](../fixtures/galaxy-role.reference.json), SHA-256
`1a051a407308b947d1eecf9ae4ce7dbc1a52a82672d3d54485ce1853b1db156e`.
Recorded from 2027-01-02T01:01:17Z to 2027-01-02T01:01:25Z with Node 24.22.3
and Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`. All
12 cases use `separateMajorMinor: false`, the source's PEP 440 default
on stable triples and its effective `replace` strategy. The fixed
clocks are decision inputs, not archival retrieval dates.

| Role and starting version | Condition | Source result |
|---|---|---|
| `yatesr.timezone` 1.2.0 | No delay | Current |
| `yatesr.timezone` 1.0.0 | No delay | 1.2.0 |
| `yatesr.timezone` 1.1.0 | One day plus 30 minutes | Pending at second 1572315671; 1.2.0 one second later |
| `yatesr.timezone` 1.0.0 | Same delay, earlier instant | 1.1.0; 1.2.0 still waiting |
| `yatesr.timezone` 1.1.0 | One day, zero buffer, earlier instant | 1.2.0 |
| `DataDog.datadog` 4.22.0 and `datadog.datadog` 4.23.0 | No delay | Both current |
| Both owners, 4.20.0 | No delay | 4.22.0 and 4.23.0 respectively |
| Both owners, 4.20.0 | One day plus 30 minutes | Both pending |

The timezone role has three dated releases. The newest normalized
`created` is `2019-10-28T01:51:11.502Z`. The second page has two
case-distinct owners, each with eleven releases; the V1 source ignores
`release_date` when `created` is absent. It does not borrow the other
owner's newer version. All 25 ordered release records were checked.
Across 24 lookups and 24 in-memory reads, there were six edits, three
initially current manifests and three initial holds. The second scans
had no ready changes and four pending updates.

```sh
python3 -B scripts/galaxy_role_source.py --reference-root "$REF" \
  --node "$NODE" --verify fixtures/galaxy-role.reference.json
```

## Offline plan and patch

Supply a single `galaxy_role` object alongside an empty `releases`
map and `time.now` in whole UTC seconds. The object contains:

- `observed_at`, no later than `time.now`;
- `query.packageName` (for example `DataDog.datadog`),
  `query.registryUrl` (`https://galaxy.ansible.com/`) and the matching
  `query.url` ending in `api/v1/roles/?owner__username=DataDog&name=datadog`;
- `body`, the complete V1 role search response, not a flat mirror list.

The query identifies supplied data; Renovo does not contact the URL.
Use one root `requirements.yml` with the following layout:

```yaml
roles:
  - name: DataDog.datadog
    version: "4.20.0"
```

Set `separateMajorMinor: false` without explicit versioning, package
rules or a range strategy. The declared version must appear in the
selected role's catalog. All versions must be stable numeric triples,
the observed intersection of the two version orderings. The page may
be wholly dated or wholly undated for that role. Do not supply other
catalogs, source mappings, or publication times. Mixed date coverage,
alternate sources, aliases, extra roles, collections and multiple
manifests are outside this profile.

The [native comparison](../scripts/galaxy_role_native.py) consumes the
two full JSON pages. The [Rust tests](../tests/galaxy_role.rs) use the
projected records plus separate controls for reversed search results,
fractional precision, absent `created` and sibling declarations.

```sh
python3 -B scripts/galaxy_role_native.py --reference-root "$REF" \
  --binary "$BINARY" --legacy-binary "$PREVIOUS"
```

## Observed native results

[CLI observations](ordinary-reference-evidence/independent-d63152f4-galaxy-role.json), SHA-256
`165c3fb73d5c0de6186eb31ae436fd3b3ecc8a02b4df417514838aaccada0da0`.
All 12 initial plans matched the source's ready choices, the six
patches changed only the intended version and all 12 fresh plans
selected no additional update. For the two undated, age-gated cases
the planner reports a missing timestamp and proposes nothing. This
comparison does not claim the source's pending-report format.

Both binaries produced identical output on all 31 old label-only
commands and eight flat inventory commands. Two differences **between
input formats** are intentional: at the earlier second, labels alone
select 1.2.0 for both `before` and `older`, whereas the supplied page's
default 30-minute buffer leaves the first unchanged and selects 1.1.0
for the second. An explicit zero buffer selects 1.2.0 on both.

The adjacent comparisons matched another 242 stdout pairs: 116 Hex,
75 Helm and 51 HTML. One additional old HTML inventory read is not
counted as a pair. A first local aggregation expected a `project_code`
field on the Helm native report. It is recorded in the source fixture
instead. The corrected aggregation verified its SHA and false value
and the explicit Helm execution flags against the same seven raw
reports. No CLI was rerun and no result was replaced.

Verification started 2027-01-02T01:26:29Z on Rust 1.101.0 with mold
and one build job. Formatting, all 134 ordinary tests in 22 selected
suites (zero skipped), strict all-target/all-feature Clippy and the
debug build passed. CLI comparison ran from 2027-01-02T01:32:57Z to
2027-01-02T01:33:06Z. Both archives were restored and checked locally.

- Candidate `d63152f4148c04b2b4265ddddf0a5808cb81f6e9b6181a8c5d1a6744e4ebb653`,
  source tree `532ee84530da09daf46e1a430170b85e040df4e2a025fb5621440b57a42edcfb`,
  binary SHA-256 `da276742f040a705d18d84b3ffb6dcc70d5139acec76a434057b962bd85bda79`,
  gzip SHA-256 `a79f93923f56c297d7623bfb09e862b0780b8167b0d95462711c4de45db61497`.
- Baseline production tree `6fcc73b2cf080918a47265c1f46da35e0277c6fabf0edd2e7deb628d1b3b2df1`
  from the parent `2d9c688e20e087e5c242fe23836cd7a4b0322f2e1dd9bedde527d41de3fcdf68`,
  binary SHA-256 `3d89eb7b6135dc90364660937936b70258ed410f3ecabaebad1cf9ecc2c3c66a`,
  gzip SHA-256 `27e62376c3961d4bd500ee96cba6af781b3a35a9a42f9140141af0771f5c54cd`.
- Nextest log SHA-256 `8dd07659467b8fa8a85585b530262a162434e95a672a550d3888ff9a3b0cfbce`.
- Clippy log SHA-256 `e11e0f99058c631df123bdaf0355a78c8cd1b6df5496c1c4acc7889280c12e72`.
