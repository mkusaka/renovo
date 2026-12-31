# Review a Renovate configuration migration

Use this walkthrough to inspect a configuration, review supported
conversions and test an offline plan before reviewing the committed
configuration. The example uses a synthetic package, candidate release
and clock. Run it from the Renovo source root with a trusted executable,
Python 3 and Git.

## Inspect and convert a local copy

```sh
RENOVO="$(realpath target/debug/renovo)"
DEMO="$(mktemp -d)"
trap 'rm -rf -- "$DEMO"' EXIT

cat > "$DEMO/legacy.json5" <<'JSON5'
{stabilityDays:1,packages:[{packageName:'demo',rangeStrategy:'bump',groupName:'demo'}]}
JSON5

"$RENOVO" inspect-config < "$DEMO/legacy.json5"
"$RENOVO" migrate < "$DEMO/legacy.json5" > "$DEMO/converted.json"
"$RENOVO" inspect-config < "$DEMO/converted.json"
"$RENOVO" migrate < "$DEMO/converted.json" > "$DEMO/second.json"
cmp "$DEMO/converted.json" "$DEMO/second.json"
```

The first inspection reports two unsupported root keys and zeros for the
other counters. `migrate` converts `stabilityDays` to
`minimumReleaseAge: "1 day"`, `packages` to `packageRules`, and the package
selector to `matchPackageNames: ["demo"]`. The converted configuration
has four zero counters and the second conversion produces identical bytes.

Review the converted options and rule order locally. Inspection returns
a report even when counters are nonzero. Stop on a malformed document,
unresolved preset or retained unsupported setting. The in-memory
conversion can preserve unrelated settings and drops JSON5 comments.
Keep configuration output private.

For a real read-only negative control, point `SNAPSHOTS` at the
[staged public corpus](public-replay.md#stage-the-public-inputs). Inspect
Pi's original policy with the command below. The report counts two
unsupported root keys, eight unsupported rule keys and one unresolved
preset. The configuration names that preset as `config:best-practices`.
The full bundle requires manual review.

```sh
"$RENOVO" inspect-config < "$SNAPSHOTS/pi-speed-mode/renovate.json5"
```

### Legacy manager selectors

In package rules, legacy `managers` and `datasources` arrays migrate to
`matchManagers` and `matchDatasources`. Existing identifier conversions
apply after the rename. For example, `["regex"]` becomes
`["custom.regex"]` in the manager selector and `["node"]` becomes
`["node-version"]` in the datasource selector. If a rule supplies both
spellings, stop and resolve the conflict before converting it.

The conversion is limited to arrays in root `packageRules`. Pinned Renovate
can rename scalar selectors without normalizing their legacy identifiers
and can migrate rules nested under a manager. Renovo leaves nested rules
outside this conversion and refuses scalar selectors. Pinned Renovate can
also pick the last spelling when both are present. Renovo holds that case
regardless of key order.

The public Pi replay compares an explicitly legacy-spelled copy of its
reviewed rules. It requires the result to match the original policy
without enabling the full bundle.

### Legacy role and update-kind selectors

Root package rules can convert `depTypeList` to `matchDepTypes` and
`updateTypes` to `matchUpdateTypes`. Both array and scalar values keep
their shape. For example, `depTypeList: ["devDependencies"]` together
with `updateTypes: ["patch"]` selects development patches while leaving
runtime patches and development minor updates outside that rule.
Resolve old and new spelling conflicts manually. Nested rules and
unsupported selector shapes still require review.

### Legacy wildcard selectors

A positive `packagePattern: "*"` or `packagePatterns: ["*"]` becomes
`matchPackageNames: ["*"]`. The wildcard covers scoped and unscoped package
names. A mixed rule with `packagePatterns: ["*", "^only-"]` and
`excludePackageNames: ["blocked"]` becomes
`matchPackageNames: ["*", "/^only-/", "!blocked"]`. The wildcard satisfies
the positive selector, and the exclusion removes `blocked` from that
rule. Candidate21 matched pinned Renovate on all nine decisions.

An `excludePackagePatterns: ["*"]` entry still migrates to the invalid
regex selector `"!/*/"`, which the planner rejects. Stop for manual
review of the intended exclusion.

## Check the effective plan

The planner takes a JSON snapshot with the configuration encoded as a
string. This example compares the second before the release-age cutoff
with the exact cutoff.

```sh
python3 - "$RENOVO" "$DEMO/converted.json" <<'PY'
import json
from pathlib import Path
import subprocess
import sys

binary, config = sys.argv[1:]
published = 1703980800
snapshot = {
    "config": Path(config).read_text(encoding="utf-8"),
    "files": {"package.json": '{"dependencies":{"demo":"1.0.0"}}'},
    "releases": {"npm:demo": ["1.0.1"]},
}
for age in (86399, 86400):
    snapshot["time"] = {"now": published + age, "published": {"npm:demo": {"1.0.1": published}}}
    output = subprocess.check_output([binary, "plan"], input=json.dumps(snapshot).encode())
    plan = json.loads(output)
    groups = {group["name"]: [update["next"] for job in group["jobs"]
                              for update in job["updates"]]
              for group in plan["groups"]}
    expected = {} if age == 86399 else {"demo": ["1.0.1"]}
    if plan["warnings"] or groups != expected:
        raise SystemExit("Unexpected migration plan")
    print(age, groups)
PY
```

Expect no group at 86,399 seconds and one `demo` group proposing `1.0.1`
at 86,400 seconds. For repository review, hold the snapshot, release
catalog and timestamps fixed when comparing policies. Inspect group
membership, proposed versions, warnings and workspace holds. A group
count alone cannot establish equivalent behavior.

Use `migrate --renovate-age-buffer` only when intentionally adopting
Renovate's omitted age-buffer behavior. In this example it adds 30
minutes and moves the cutoff to 88,200 seconds. `migrate --npm-auto` is a
separate opt-in that can suppress manifest edits when a range already
allows the candidate. Review those plans explicitly. [Migration options](planner.md#explicit-migration)

For ordinary read-only `plan` on exact stable npm production or
development declarations without aliases, `timestamp-optional` clears the
age wait when a candidate has no publication timestamp. Every supplied
`package.json` is checked, including declarations omitted by extraction.
`optionalDependencies` and `peerDependencies` must be absent or empty objects.
The pinned comparison matches
all twelve optional-mode observations, including the two missing-timestamp
cases where required mode holds the candidate. Known timestamps still
enforce the threshold. Review the difference before changing policy.
JSON5 Unicode escapes in the root key or value are decoded before
validation. Duplicate decoded keys, preset-only settings, scoped behaviour
overrides, ranges and mixed managers fail the narrow check. The optional
setting remains outside migration, evidence generation, patch preparation
and digest verification.

The opt-in two-manifest replay compares both timestamp modes against the
prepared pinned Renovate checkout. It runs twenty plans covering a root
age and buffer, an npm manager override, an ignored package, missing and
future timestamps, and the exact cutoff and preceding second.

```sh
python3 -B scripts/npm_timestamp_matrix.py "$RENOVATE" --binary "$RENOVO"
```

### Explicitly disabled automerge

Explicit read-only `plan` accepts a direct root `automerge: false`, with or
without `platformAutomerge: false`. The resulting plan is identical to one
with neither option. `platformAutomerge: false` alone does not disable
Renovate-managed merges. Active values, scoped values, preset-provided
values and merge type settings still fail ordinary planning. Patch and
evidence commands retain strict configuration validation.

The opt-in Pi comparison checks the original public policy and a
two synthetic variants against pinned Renovate. The TypeScript patch
and minor rules still enable automerge when only the original root flag
is disabled. Disabling the matching rule flags as well changes the
effective result. The driver then compares
the exact native plan for the isolated disabled projection and requires
the full original policy to remain held.

```sh
python3 -B scripts/pi_disabled_automerge.py "$SNAPSHOTS" \
  --root "$RENOVATE" --binary "$RENOVO"
```

## Check the committed configuration

`migrate-check PATH BASE_SHA` reads the selected committed config at the
expected HEAD. The setup below writes only to the disposable example
repository. The migration check itself returns a status and the revision.

```sh
REPO="$DEMO/repo"
mkdir "$REPO"
cp "$DEMO/legacy.json5" "$REPO/renovate.json5"
cp "$DEMO/converted.json" "$REPO/.renovaterc"
cat > "$REPO/renovate.jsonc" <<'JSON5'
{
  // Keep this explanation when converting the file.
  stabilityDays:1,
  packages:[{packageName:'demo',rangeStrategy:'bump',groupName:'demo'}]
}
JSON5
printf '%s\n' "{extends:['config:best-practices'],stabilityDays:1}" > "$REPO/renovate.json"

(
  cd "$REPO"
  export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
  git init -q --template=
  git add .
  git -c user.name=Fixture -c user.email=fixture@example.invalid \
    -c commit.gpgSign=false commit -qm 'Migration review fixtures'
  base="$(git rev-parse HEAD)"
  "$RENOVO" migrate-check renovate.json5 "$base"
  "$RENOVO" migrate-check .renovaterc "$base"
  "$RENOVO" migrate-check renovate.jsonc "$base"
  if "$RENOVO" migrate-check renovate.json "$base"; then
    exit 1
  fi
)
```

| Result | Review decision |
| --- | --- |
| `ready` on `renovate.json5` | A supported conversion is available for local review. Check the effective plan before adopting it. |
| `current` on `.renovaterc` | Supported transformations leave the committed configuration unchanged. |
| `review_comments` on `renovate.jsonc` | Stop and preserve the comments during manual conversion. |
| `migration check failed` on `renovate.json` | Stop. A successful text conversion cannot make an unsupported preset executable. |

A stale base also fails. Capture the expected revision again only after
reviewing what changed. The walkthrough ends at inspection and local plan
comparison. A `ready` result establishes neither equivalence on actual
repository inputs nor authority to create a branch or publish changes.
