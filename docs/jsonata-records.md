# Direct JSON dependency records

Use a direct selector when the JSON file already contains dependency
records. The example below reads every entry in `tools.pins`.

```json
{
  "customManagers": [{
    "customType": "jsonata",
    "fileFormat": "json",
    "managerFilePatterns": ["tools.json"],
    "matchStrings": ["tools.pins"]
  }]
}
```

```json
{
  "tools": {
    "pins": [
      {"depName": "alpha", "datasource": "npm", "currentValue": "1.0.0"},
      {"packageName": "beta", "datasource": "npm", "currentValue": "1.0.0"}
    ]
  }
}
```

Use `$` for a root object or array. Paths such as `$.tools.pins` and
`tools.pins` are equivalent. Each path step traverses arrays of objects in
source order. Absent paths and empty arrays yield no dependencies. The
parser accepts at most 16 dotted ASCII identifiers of up to 128 bytes
each, starting with a letter or underscore. Backticks quote a single literal
key, including spaces, dots, hyphens, slashes, `@` and initial digits.
For example, `` $.`@team/tools`.`v.1` `` selects the exact key `v.1`
inside `@team/tools`. The same syntax works inside a projection.
Unquoted keywords (`true`, `false`, `null`, `and`, `or`, `in`), escapes,
arbitrary indexes, wildcards and function calls are rejected. Renovo
never evaluates a JSONata program.

A single terminal array index (`$[0]` or `tools.pins[1]`) selects a single
object. The index is canonical decimal 0 through 4095. Before that index,
all path steps must traverse literal object keys only; intermediate arrays and
terminal nonarrays are held. A missing path or out-of-range index is empty.

Each selected object must supply one name (`depName` or `packageName`),
a `datasource` and an unescaped `currentValue` string containing a literal
semantic version. A literal `depNameTemplate`, `packageNameTemplate` or
`datasourceTemplate` may supply an omitted field. The entire extraction
fails on conflicting templates, additional record fields, duplicate keys,
invalid values or overlapping matches. This includes extra instructions
such as `registryUrl` and `versioning`. For differently shaped catalogs,
use an [explicit projection](planner.md#structural-json-projections).

Files ending in `.jsonc` can additionally include comments and trailing
commas, while all keys and strings use ordinary JSON syntax. Other files
continue to use strict JSON in the structural subset. No general JSON5
parser or additional expression syntax is added.

The existing 1 MiB document limit and 4,096-match limit apply. Edits use
the original byte range of each version and re-extract the dependencies
afterward. Matching version text elsewhere in the file stays unchanged.
No registry lookup, credential access or package execution occurs during
extraction.

## Filtering a mixed catalog

Use `tools[datasource="npm"]` to select npm records in a mixed catalog.
A filter can also precede an explicit projection. For example:

```json
{
  "customType": "jsonata",
  "fileFormat": "json",
  "managerFilePatterns": ["tools.json"],
  "matchStrings": [
    "tools[kind='node'].{\"depName\":name,\"currentValue\":pin.version,\"datasource\":\"npm\"}"
  ]
}
```

Only the final selector step accepts one string equality or inequality test. The left side
must be a single key distinct from the field containing the version. The
right side is a single- or double-quoted literal of 1–128 ASCII letters,
digits, spaces, underscores, hyphens, periods, slashes or `@` characters.
Comparison is case-sensitive. A missing field skips the row for either
operator. For example, `tools[datasource!="npm"]` selects only records
with a present string datasource other than lowercase `npm`.
A non-string filter value, duplicate key anywhere or invalid selected
record fails the entire extraction. Filters never evaluate functions or
compound expressions. Renovo rechecks the selected spans after edits.

## Verification

Run `python3 -B scripts/jsonata_records_oracle.py CHECKOUT --binary target/debug/renovo`
with the pinned Renovate checkout. Fifteen fixed cases compare the extracted
names, datasources and versions, including empty results. The package-rule
comparison also checks all four bounded length-order operators on the local
names of two npm aliases. Native tests in
`tests/custom_json_records.rs` also exercise grouped publication, malformed
records and parser limits. Two CLI scenarios check the full extraction,
plan, patch and replay sequence. A JSON selector and a regex in the same
directory produce two jobs, as do JSON selectors in separate directories.
Missing releases on either side hold the whole group. An unsupported
registry override prevents even the unrelated file from being patched.

### Public mixed-manager replay

`scripts/public_manager_oracle.py` also reads the hash-checked
`pi-speed-mode` manifest. An explicit JSONata projection targets the two
exact development pins, `oxfmt` and `oxlint`. Only those version strings
reach the reference JSONata extractor. Renovo edits the original manifest
and a synthetic workflow annotation using the repository's regex manager.
The check requires one group, two manager-specific jobs, exact patches
and an empty follow-up plan. Withholding any one of the three synthetic
release pages must suppress the entire group. This exercise uses an
isolated test configuration and does not enable the full repository policy.
