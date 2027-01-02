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

Native source-only draft is not yet verified. The intended ordinary scope
is a root .py file with a sole complete script metadata block, exact
canonical PyPI pins, no other script code or metadata, no accompanying
script/Poetry/uv/Pipfile lock, and explicit manager opt-in. The existing
literal editor stays unchanged; earlier general script extraction and
label-only behavior are not widened. No actual runtime, solver, transport
or publication authority is claimed.
