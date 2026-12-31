# Public migration inventory

Run the opt-in inventory against the parent directory created by
[`stage_public.py`](public-replay.md#stage-the-public-inputs), the prepared
pinned Renovate checkout and a trusted Renovo executable.

```sh
python3 -B scripts/public_migration_inventory.py "$DESTINATION" \
  --root "$RENOVATE" --binary target/release/renovo
```

Candidate24 verified 63 files across 43 staged snapshots. Two snapshots
contain a reviewed Renovate policy. Both convert without semantic changes,
and neither full policy is supported for planning.

| Policy | Unsupported root keys | Unsupported rule keys | Unresolved presets | Read-only inspection holds |
| --- | ---: | ---: | ---: | --- |
| eslint-plugin-with-tsc-error | 5 | 0 | 1 | Best-practices bundle, commit body, dashboard, post-update options and PR limits |
| pi-speed-mode | 2 | 8 | 1 | Best-practices bundle and automerge |

The other 41 entries are reported as `policy_not_staged`. This describes
only the digest-pinned inventory. Files absent from that inventory are
excluded even if present in the staging directory. A missing expected
file, digest mismatch or malformed inspection fails the report.

Raw configuration counts, best-practices inspection and in-memory
conversion remain available for both policies. The replay checks the
conversion against the original decoded object and verifies idempotence.
Full planning and flagged conversion still reject both policies. The tool
reports no file contents, configuration values or local paths. It
performs no package lookups, does not modify the staged files and does
not authorize branch creation or publication.
