# Puppet Forge: one exact Puppetfile declaration

The [source comparison](../scripts/puppet_forge_source.py) supplies the
pinned `puppetforge-response.json` to the original datasource and schema,
without contacting the registry. The historical response contains one
module and four releases. Its SHA-256 is
`38dd0151b141243a00f197d1d9f21a9fb6ffeb7854cfc48276548dbca02dbaa3`.
The source's normal default registry is `https://forgeapi.puppet.com`.
Only the exact module request
`/v3/modules/puppetlabs-apache?exclude_fields=current_release`
is matched in memory.

Each synthetic root Puppetfile has one line, for example
`mod 'puppetlabs-apache', '6.5.1'`. There is no repository checkout,
custom forge, Git tag, `metadata.json` range or lock. Download paths in
the response are text only; the test never retrieves those files.
The manager, lookup, automatic replacement and fresh scan use only a
disposable Puppetfile. No Puppet, Ruby or project code runs.

## Publication times

The source decision clock is fixed. The offset is part of each release
record, not the local timezone, and the top-level module timestamps
do not determine the delay.

| Release | Supplied created_at | UTC |
|---|---|---|
| 6.4.0 | 2021-08-02 06:49:41 -0700 | 2021-08-02 13:49:41 |
| 6.5.0 | 2021-08-24 08:20:22 -0700 | 2021-08-24 15:20:22 |
| 6.5.1 | 2021-08-25 04:16:27 -0700 | 2021-08-25 11:16:27 |
| 7.0.0 | 2021-10-11 07:47:24 -0700 | 2021-10-11 14:47:24 |

## Observed lookup and edit

The pinned manager emitted `puppet-forge` with the hyphenated package
name, no dependency type, `semver-coerced` versioning and `auto`
resolving to `replace`. The lookup disables `separateMajorMinor`.
All four release timestamps, their relative download paths and the
release registry metadata matched the archived response.

| Case | Start | Clock (s) | Delay (s) | Source outcome |
|---|---|---:|---:|---|
| current | 7.0.0 | 1634051843 | 0 | No edit |
| latest | 6.4.0 | 1634051843 | 0 | 7.0.0 major |
| before | 6.5.1 | 1634051843 | 88200 | 7.0.0 pending |
| after | 6.5.1 | 1634051845 | 88200 | 7.0.0 major |
| zero | 6.5.1 | 1634051843 | 86400 | 7.0.0 major |
| earlier | 6.5.0 | 1634051843 | 88200 | 6.5.1 patch, waiting for 7.0.0 |

All six fresh scans had no additional ready edit. In `before` and
`earlier`, 7.0.0 remained pending. The one-day delay includes the
source's implicit 30-minute buffer unless explicitly set to zero.

The [recorded source output](../fixtures/puppet-forge.reference.json)
has SHA-256 `39b4adb06812bffbd81361862aa04d9ef89dfa9ce0d97f77a051b6833db7f37f`.
From 2027-01-02T04:41:48Z through 2027-01-02T04:41:54Z there were
six initial decisions, four literal edits, six fresh scans and twelve
in-memory responses. This used Node 24.22.3 and Renovate
`f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

```sh
python3 -B scripts/puppet_forge_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/puppet-forge.reference.json
```

This observation does not cover arbitrary Forge catalogs, withdrawn
or deprecated releases, other time formats, unpinned values, multiple
modules, custom registries or transport.
