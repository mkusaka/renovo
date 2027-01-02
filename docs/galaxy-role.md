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
