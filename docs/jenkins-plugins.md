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
