# Jenkins plugin versions in an ordinary text file

The [offline source comparison](../scripts/jenkins_plugins_source.py)
reads the two synthetic `foobar` objects from the pinned Renovate
Jenkins datasource test. It does not run the test itself. Both the
manager and the datasource run against a single disposable
`jenkins/plugins.txt` and two in-memory responses. No Jenkins instance,
plugin, registry request, project code, source URL, artifact or lock
worker is involved.

## The two response bodies

The original datasource first reads the plugin name and SCM metadata
from `current/update-center.actual.json`, then reads release metadata
from `current/plugin-versions.json`. The recorded registry is
`https://updates.jenkins.io`. The immutable test input is
`lib/modules/datasource/jenkins-plugins/index.spec.ts`, SHA-256
`20024e2a260210d24592901f1d1be2b742020ee2a3e8df8516d236c49d20468a`.

| Plugin version | Original field | Source timestamp (UTC) |
|---|---|---|
| 1.0.0 | No date | None |
| 2.0.0 | `buildDate: Jan 02, 2020` | 2020-01-02 00:00:00 |
| 3.0.0 | `releaseTimestamp: 2020-05-13T00:11:40.00Z` | 2020-05-13 00:11:40 |

The third version also has `requiredCore: 2.164.3`. The datasource
emitted a Jenkins constraint of `>=2.164.3`; the input specified no
core and the effective constraint filter was `none`. The result is
not evidence that this plugin runs on any particular Jenkins version.

## Observed results

The manifest contains a single line such as `foobar:1.0.0`. The
manager produced one dependency with Maven versioning and an automatic
strategy resolved to `replace`. Each case disables `separateMajorMinor`.
The one-day and 133-day minimum ages include a thirty-minute buffer
unless explicitly set to zero. The second pair of clock boundaries
checks the date-only fallback separately from the exact timestamp.

| Case | Current | Clock (s) | Effective delay (s) | Ready edit | Fresh pending |
|---|---|---:|---:|---|---|
| current | 3.0.0 | 1589416899 | 0 | None | None |
| latest | 1.0.0 | 1589416899 | 0 | 3.0.0 | None |
| before | 2.0.0 | 1589416899 | 88200 | None | 3.0.0 |
| after | 2.0.0 | 1589416901 | 88200 | 3.0.0 | None |
| zero | 2.0.0 | 1589416899 | 86400 | 3.0.0 | None |
| earlier | 1.0.0 | 1589416899 | 88200 | 2.0.0 | 3.0.0 |
| build-before | 1.0.0 | 1589416199 | 11493000 | None | 3.0.0 |
| build-after | 1.0.0 | 1589416201 | 11493000 | 2.0.0 | 3.0.0 |

The unmodified pinned source made eight initial decisions, five
literal edits and eight fresh scans. All fresh scans had no further
ready edit at the original clock. There were 16 lookups and 32
in-memory response reads from 2027-01-02T06:36:17Z to 06:36:27Z.

The [recorded observations](../fixtures/jenkins-plugins.reference.json)
have SHA-256 `4ed55d80de86e171712a650d5694cf86951bcf5cfa8fe10e6401ac9a0d36d6c6`.
To verify against Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`
and Node 24.22.3:

```sh
python3 -B scripts/jenkins_plugins_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/jenkins-plugins.reference.json
```

This comparison is not a live catalog or an installation test. It does
not cover YAML, multiple plugins, a custom update site, explicit core
requirements, unconstrained versions, other Maven qualifiers or a
running Jenkins service.

## Ordinary offline plan and patch

The optional `jenkins_plugins` field binds a single `jenkins/plugins.txt`
line, its plugin name and two supplied response bodies to the ordinary
`plan` and `patch` commands. Set `files` to the manifest map,
`config` to the JSON string `{"separateMajorMinor":false}` with any
observed age settings above, `releases` to `{}` and `time.now` to the
case clock. Inside `jenkins_plugins`:

- `observed_at` is the supplied snapshot clock (Unix seconds).
- `query` contains `packageName: "foobar"` and
  `registryUrl: "https://updates.jenkins.io"`.
- `responses` is the complete URL-keyed pair in the recorded fixture.
  Neither URL is fetched; source and download links remain metadata.

The adapter admits canonical numeric triples only. For these pins the
ordinary numeric comparison has the same ordering as the observed Maven
versions. An undated oldest row cannot be an upgrade because the current
pin must appear in the catalog. All later rows require a date. The
`buildDate` fallback is interpreted at midnight UTC, not in the local
time zone. The controller does not infer a Jenkins core version.

The [native comparison](../scripts/jenkins_plugins_native.py) validates
the source fixture and re-reads the two data literals from the pinned
public example without running that test. Reproduce the comparison with
the executable under test and an independent previous build:

```sh
python3 -B scripts/jenkins_plugins_native.py \
  --reference-root "$RENOVATE" --binary "$RENOVO" \
  --legacy-binary "$PREVIOUS"
```

### Verified scope

Eight plans, five literal patches and eight fresh plans agreed with
the recorded ready choices and edited bytes. This checks that no further
edit was ready. It does not assert native display parity for pending rows.
The regular tests also check the two clocks on a retained observation,
and keep multiple plugin lines and undated upgrade rows out of scope.

The previous executable and candidate returned identical output for
23 paired label-only commands and both inventory operations. The label
wire does not implicitly add the source’s 30-minute buffer. Its ready
choices differ from the supplied-site mode as follows:

| Case | Prior label mode | Supplied site |
|---|---|---|
| before | 3.0.0 | None |
| earlier | 3.0.0 | 2.0.0 |
| build-before | 2.0.0 | None |

The adjacent Puppet Forge comparison also preserved 35 pairs of CLI
outputs (16 supplied, 17 labels and 2 inventory commands).

The run started at 2027-01-02T06:45:54Z on official Rust 1.101.0
with mold and one build job. Formatting, 32 tests in 6 selected suites
(`cargo test`, none ignored or filtered), strict all-target/all-feature
Clippy and the offline debug build passed. The archived candidate
was restored and compared byte for byte to the compiled executable.
The earlier executable was independently restored and verified.

The baseline is the preceding Puppet Forge debug build with the same
production tree as the source-only parent.

- Candidate `d3d7343b612f0416cd4626f6039695fbc9f18748846669755ff731f892f87e14`,
  source tree `35758edfa14db853be21661ad11851dde557f14af8f84dc260a5b17f52cc5eb1`,
  binary SHA-256 `afc79e89ac467e252ea76fcb4052d981d3c8287e9693ca69274ab33511691b7e`,
  gzip SHA-256 `5675043b1bdbd36098bf0b641dc56b309388f85bb010e064aaf2a6f29a088006`.
- Parent `682dd960c27935c6a88ef6ace3fe8db53f0d1913fae8cb230abd707c478e9000`,
  source tree `28472018c0dd0504fdeace5b9a9a050ed1037eae0e32a3422cbb13feaf1594f7`,
  baseline binary SHA-256 `ce4ec55f3d91e68e0d2cb62aa29e12ab973feca2a99a2d040e1c113828ecad03`,
  gzip SHA-256 `d49b1ca79c943673fb345acbeabf61a456c12d84fb9409792dabf7e8ae592077`.
- Cargo test log SHA-256 `a0058b34bfa3a79c45b9ae2e6415f977c25d668155d73fd5d699f7eb108ffd71`.
- Clippy log SHA-256 `739858927c452b60ca96537feb84fc1d9c8b21a1f26eddcb457a35e0d568a13b`.
- Native comparison SHA-256 `2f606e446ecfa98e1338803cd199c28542df995e8275f1340e21cf3718fbd9e7`.
