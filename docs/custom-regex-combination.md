# Fixed ordinary custom.regex combination source scope

Pinned Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, exact upstream
`lib/modules/manager/custom/regex/index.spec.ts` SHA
`e84dfe3417bba903ba00d477a110f51a7389b4f4057cf8263695c18b1da9a148`,
`__fixtures__/ansible.yml` SHA
`86333cce3383d467dcaac80d73a86fdccd6bb007810f6aaf9304e37a7807e5b4`.
Source `handleCombination` merges pattern matches, retaining the version
pattern's `replaceString`. Later matching values override earlier ones in
upstream. This is broader than the intended narrow ordinary native scope.

Actual source replay `scripts/custom_regex_combination_source_oracle.py`
exit 0 (2.98s): seven cases, six complete ordinary source extraction / fixed
synthetic lookup / literal edit / fresh replan, twelve in-memory lookups,
five changed files and one already-current case, plus one ambiguous source
extraction-only observation. No actual registry/digest lookup, workflow,
package/tool execution, provider/Git/PR operation or authority.

- Exact upstream Ansible fixture direct split fields, reversed source
  pattern order, and a three-present-field registry/repository name
  template: `prom/prometheus` or `docker.io/prom/prometheus`,
  `v2.21.0` to `v2.21.1`. The independent version line is the replacement
  string; unrelated `someother_version` remains exactly unchanged.
- Controlled ordinary npm separate name/datasource/version captures,
  scoped name template with version first, and already-current head.
  `1.2.3` to `1.2.4` exact literal, CRLF/other equal text preserved.
- The pinned ambiguous multiple-match source fixture extracts
  `prom/prometheus` with `0.12.0` (upstream last-wins). Only extraction is
  observed for that row; no lookup/edit/fresh stage is performed. Native
  must hold this shape, not silently choose a last-wins declaration.

`fixtures/custom-regex-combination.reference.json` SHA-256
`3663f9bf740893259fbd1a7c2ea2c4f824d15fd24f34bb7c12ab8800a8751811`.
All expectations are independent source output and fixed input byte data.
Native integration/verification is pending.
