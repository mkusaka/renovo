# Fixed ordinary PEP 723 inline dependency metadata

The pinned Renovate PEP 723 manager is opt-in. The independent fixed source
comparison explicitly selects it for a root Python script file containing
only inert comments and a single script metadata block. It reuses the
same archived NumPy and azure-cli-monitor project JSON receipts, not a live
registry response. No Python code, interpreter, package, uv, lockfile or
worker was run. The pure source extraction/lookup/literal edit/fresh
scan passed ten cases (five single and five paired), fifteen exact owners,
30 in-memory requests, 8 edited files and 11 ordered literal changes.
The raw source fixture SHA256 is
`f2a4c530cf820d76808310f30be7ad623db7dc8bbd2d526577557b83018eae73`.

Fresh exact next integrated native comparison passed. The intended ordinary scope
is a root .py file with a sole complete script metadata block, exact
canonical PyPI pins, no other script code or metadata, no accompanying
script/Poetry/uv/Pipfile lock, and explicit manager opt-in. The existing
literal editor stays unchanged; earlier general script extraction and
label-only behavior are not widened. No actual runtime, solver, transport
or publication authority is claimed.

Exact production tree
`857239f4a2e94a0a1da7e4207be09b34867778f4268fa8222a59adb53b342b91`
passed targeted ordinary30/30 (metadata12 including all PyPI9, Jenkins3,
pure sections1, Go17), fmt, strict all-target/all-feature Clippy2m54 and
doc. The initial new test failed because its include_bytes filename
referenced the earlier Poetry receipt; only the fixture path was corrected
to the actual PEP 723 receipt, with original digest/expectations and
production unchanged. Corrected fresh tests all passed.

Fresh exact release10m10: binary SHA256
`6ede7ec850ace48e4fac1cd25b7b1e388bc1db0aa608b9f93d2c76e37d2c39bb`,
gzip SHA256
`f8a19f4d9de113c4ff0cc82379a468ede85c18809b87b9f224db18490a758620`,
independent restoration cmp. Independent native comparison: 34 compact +34
full source commands, 60 earlier label-only commands,6 inventory commands,
all ten initial/intermediate/fresh literal cases exactly,4 observed source
pending (no reporting claim). The complete new 153-stage ordinary replay
subsequently passed from first stage to terminal exit0 with unchanged binary
and previous baseline digests.
