# Fixed ordinary Home Assistant manifest exact Python dependencies

Pinned source-only ordinary extraction/lookup/edit/fresh comparison
of one root manifest.json with domain, name and literal requirements,
using the same fixed NumPy and azure-cli-monitor PyPI project
receipts. All ten cases, 15 exact owners and 30 mocked lookups
passed; eight manifest changes, 11 exact literal edits.
SHA256 7ca88fc8e11a2accdd1a4f538128b94593df424580b9d2d5f3cb3496d76cbfc0.
No Home Assistant runtime, Python project code, live registry,
lock, install or worker executed. Native reproduction pending.

## Distinct root path discrepancy and supported-path observation

The first fixed original source observation at root manifest.json
is retained separately as pypi-homeassistant-root-held.reference.json
(SHA256 7ca88fc8e11a2accdd1a4f538128b94593df424580b9d2d5f3cb3496d76cbfc0).
The initial native suite failed on that path: the current existing
Home Assistant extractor accepts manifest.json only beneath components
or custom_components. Root extraction is an actual compatibility gap,
not counted as passed. We do not alter or widen root manifest dispatch
in this slice. It remains a separate backlog item for final full
ordinary manager/file-pattern compatibility, with correct Home
Assistant domain/name detection rather than unrelated manifest admission.

Independent pinned source re-observation of the ten same cases at
custom_components/example/manifest.json passed 30 lookups, eight edited
files and 11 exact literal changes. New fixed fixture SHA256
11b3ecf2807e3c9cd4c6bf1e6bf95b775658a9aab60f2085a0f7c428a882d422.
Native narrow support will be a single existing custom_components/
component/manifest.json with exact canonical domain/name/requirements
and no other scope. Native verified below. Both earlier native compile
and unsupported-path logs retained; these are not success evidence.

Fresh corrected assembled ordinary Rust target83/83 (including
nested source comparisons and explicit retained root hold), Go19/19,
fmt, strict all-target/all-feature Clippy2m37, docs, capabilities PASS.
Fresh exact source tree d5f2de5cedc099485f2181a92c0bf1369348ec01620ac91958067eee3765d0c8
release9m32, binary e4a9bc17478345b0afe127ad7b1a0467b8d927c68c753394a33313a4c0a3fa1b,
gzip f8eb434e29538d0c8a548c7bba961ef8441471637be3e5c85362b30374b5a5cc
restored cmp exact. Independent nested native 34 compact +34 full,
60 legacy label and six inventory commands PASS. Raw SHA efaebfa75258ef8a8d86d17593ee5c7d22f86c92b42a8202d8c3b817bd84b492.
Root still unimplemented, separately preserved. Complete169 assembled ordinary replay subsequently passed; see progress and raw evidence.

The earlier root discrepancy remains preserved in this historical
section. A subsequent [separate exact root profile](pypi-homeassistant-root.md)
has been independently observed and verified, with four unrelated root
no-dependency controls. That resolves only the measured plain canonical
root profile; other layouts/metadata/requirements remain separate.
