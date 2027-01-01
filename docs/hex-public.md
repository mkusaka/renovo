# Fixed public Hex JSON for ordinary Mix and Rebar pins

The [existing literal comparison](hex-literal-reference.md) supplies
synthetic release labels. This [source comparison](../scripts/hex_public_source.py)
instead supplies the complete, historical `certifi.json` at the public
Hex JSON boundary. It checks actual manager extraction, the datasource
schema and lookup, a literal edit when ready, and a fresh scan.

The pinned file is 4,476 bytes, SHA-256
`35ed2142688fd2aff5c8da5219fae0a81ae8792a9f9e18424b17586d1ef56e8d`.
Its 20 labels include 19 `inserted_at` timestamps and one undated
version, `0.3.0`. Its retirement note on `0.1.1` is a fixture control,
not a claim about a package's current status. Neither the project
homepage nor package URLs are followed.

Each input contains one direct declaration in the ordinary unlocked
`mix.exs` or `rebar.config` scope. Ten controls per manager cover
the current release, bare and explicit equality, minor and major
upgrades, an older current retirement, and four age decisions. These
use fixed clocks and `separateMajorMinor: false`. A one-day delay for
`2.5.2` compares adjacent whole seconds around the default buffer and
an explicit zero buffer. An earlier eligible version is checked
separately. No age-gated selection requires the undated release.

The worker can only overwrite its two isolated manifest files. No
fetch from a registry, package download, project-code execution, Mix
or Rebar tool, lock generation, remote action, or publication is part
of the comparison. Other registries, aliases, ranges, profiles and
projects with existing locks are outside this scope.

```sh
python3 -B scripts/hex_public_source.py --reference-root "$REF" \
  --node "$NODE" --output "$OUT/hex-public.reference.json"
```

Source comparison is pending.
