# Fixed ordinary Poetry exact PyPI project metadata

This restores the ordinary source-only scope previously observed before loss of
the local workspace. In the independent recovery environment the pinned
Renovate f9ee0f revision and Node24.22.3 were restored using their original
hashes. The source adapter ran the same five single and five paired dependency
profiles using archived NumPy and azure-cli-monitor project responses. Neither
package nor Poetry was executed, no lock was built, and no external registry
or publication operation occurred.

The first reconstructed harness failed on the extractor-only currentVersion
guard, before lookup. Poetry supplies currentValue before lookup; the
correction checks the exact numeric pin literal and compares the resolved
version from lookup to that literal. No inputs, access permissions or
selection expectations changed.

The recovered source run passed: 10 manifests, 15 owners, 30 fixed in-memory
lookups, 8 edited manifests and 11 literal edits. Three paired manifests have
independent intermediate edit states. The compact project schema, original
project raw catalog, and prior original datasource receipt all matched.

New reconstructed receipt SHA256
`8a1bb02c0917f178fce733c30bf9a658cbe464d4fbebb1cf4219e5064df62f77`.
The earlier lost raw receipt was reported at SHA256
`de3e091277ebf025455716fcfedd2557eb94af89e8373ee763b3c7e7675cf90d`.
Different recovered receipt serialization and explicit single/paired labels
are not byte-identical restoration of the old artifact.

```sh
python3 -B scripts/pypi_poetry_source.py --reference-root "$REFERENCE" --node "$NODE" --verify fixtures/pypi-poetry.reference.json
python3 -B scripts/pypi_poetry_native.py --reference-root "$REFERENCE" --binary "$RENOVO" --legacy-binary "$BASELINE"
```

The recovered integrated native comparison passed. Scope is a single root
`pyproject.toml` with only `[tool.poetry.dependencies]`, one or two distinct
exact stable PyPI pins, no Poetry/pyproject lock or poetry.toml and no
additional manifest configuration. Other ordinary manager behavior and
existing label inventory remain unchanged. No resolver, tool execution or
publication authority is claimed.

The exact integrated source tree
`2b4a6574b7a9a9544706a456079fd4c0141a7d9127135b0b8cb1b390009dc7a7`
passed fresh Rust metadata 14/14 (PyPI8, Puppet3, RubyGems3), the ordinary
branch presentation direct case1, and Go MVS16. Strict all-target/all-feature
Clippy and formatting/doc passed. Restored official Rust release 10m06s.
The new independent actual Poetry native comparison passed 34 compact and
34 full source commands, 60 previous-label commands and 6 inventory
commands, all 10 initial/intermediate/fresh cases and 4 source pending
versions. The preceding restored exact dfe853be source binary, not the
lost original archive, served as the ordinary previous-label baseline.

Current release SHA256
`eb6b52eed1d984ab4d4b611434ba41369692c55535d7abcff65b125f73f08ac8`
and gzip SHA256
`4f8693aeb7ceae8a44d496aa8817715ab21504e63da1fb2ce485fd1e86d53d8c`,
independent restoration cmp and digest checked; whole integrated replay
subsequently passed all 145 ordinary stages, after the separately recorded
source-verifier mechanical correction without production change.
