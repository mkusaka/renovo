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

## Supplying a module page

The optional `puppet_forge` input is for offline `plan` and `patch`.
Its `body` is the Forge module object, not a mirror's `results` array.
The query records the registry, package and exact module URL. The
observation time and request clock are epoch seconds. The planner
obtains versions and publication times from the same object, without
extra labels or dates. To print an example from the local fixture:

```sh
python3 -B - "$RENOVATE" <<'PY'
import json, sys
from pathlib import Path
root = Path(sys.argv[1])
record = json.loads(Path("fixtures/puppet-forge.reference.json").read_text())
case = next(c for c in record["cases"] if c["label"] == "earlier")
page = root / "lib/modules/datasource/puppet-forge/__fixtures__/puppetforge-response.json"
print(json.dumps({
    "files": {"Puppetfile": case["manifest"]},
    "config": json.dumps(case["config"]),
    "releases": {},
    "time": {"now": case["now"]},
    "puppet_forge": {
        "query": {"packageName": record["package_name"],
                  "registryUrl": record["registry"], "url": record["url"]},
        "body": json.loads(page.read_text()),
        "observed_at": case["now"],
    },
}))
PY
```

Give the JSON to `renovo plan` on stdin. Then use the same JSON with
`renovo patch <group>`, substituting the returned group name. The
result is the updated file text. No checkout or write is required.
For this clock the ready edit moves 6.5.0 to 6.5.1; the next major
is still within its delay. Planning the new file at the same clock
offers no further ready edit.

This form requires one exact, single-quoted root declaration, a
matching owner, module, release identities and stable numeric triples.
The page must supply each non-deleted release's `created_at` with the
observed `-0700` offset. A missing date or a second module is outside
the admitted shape. The existing label-only wire and mirror inventory
remain separate. The CLI compares ready edits, not pending reports.

## Native comparison

```sh
python3 -B scripts/puppet_forge_native.py \
  --binary "$RENOVO" --legacy-binary "$PREVIOUS_RENOVO" \
  --reference-root "$RENOVATE"
```

Comparison window: 2027-01-02T05:08:04Z to 2027-01-02T05:08:08Z.
All 16 supplied commands matched: six initial choices, four exact edits
and six fresh decisions. Two fresh source observations still had a
pending 7.0.0. The comparison checks the absence of another ready
edit, not the text of pending reports.

The previous binary and candidate produced identical stdout for
17 pairs of legacy label commands and 2 pairs of inventory commands.
The new request differs from the old labels in two initial decisions:
`before` offers no edit and `earlier` selects 6.5.1 instead of 7.0.0.
This matches the implicit thirty-minute buffer. With an explicit zero
buffer the candidate selects 7.0.0.

The two builds matched 68 additional RubyGems command pairs:
32 supplied, 34 label-only and 2 inventory commands.

The run started at 2027-01-02T05:01:48Z on official Rust 1.101.0
with mold and one build job. Formatting, 32 tests in 6 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The baseline is the preceding RubyGems debug build with the same
production tree as the source-only parent.

- Candidate `540bff507be4996c7b306d0e42f381b273490cd838cd45a8dd3d4308c44257e7`,
  source tree `28472018c0dd0504fdeace5b9a9a050ed1037eae0e32a3422cbb13feaf1594f7`,
  binary SHA-256 `ce4ec55f3d91e68e0d2cb62aa29e12ab973feca2a99a2d040e1c113828ecad03`,
  gzip SHA-256 `d49b1ca79c943673fb345acbeabf61a456c12d84fb9409792dabf7e8ae592077`.
- Parent `0e378023dc7a29a3cae97160cbc75b6f064b9a68353b3415711cb60483cf85d7`,
  source tree `c45aa39d8cbe178353427c5d897a0cfcf2a06312e64fbef85c4827567120b960`,
  baseline binary SHA-256 `2e0bcf038dc0ac78ff628487ab3427fa2391d018f75474c30749960a583d1f5c`,
  gzip SHA-256 `8611b824dbe2fe2b26ba1034d7dd76cfbca19f62abc5be5f5326839480fd186b`.
- Cargo test log SHA-256 `c2595524844af2e3a1a7599441498ccc0cc247f35a70b7eedc4644f01640404a`.
- Clippy log SHA-256 `56aa0ab69243cc22a4c647b8b2d4aa224840b76f3cd2c436e35368ecbe2b8301`.
- Native comparison SHA-256 `3527f591beb95a0eed6b182e0691bef2ed2cd47dfcdf71cab4dc46e6eedc241b`.
