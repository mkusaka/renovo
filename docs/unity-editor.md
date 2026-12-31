# Reviewed Unity editor version and revision pair

The pinned Unity editor manager is `unity3d` in
`ProjectSettings/ProjectVersion.txt`. It extracts `depName=Unity Editor`
and distinct lookup package names `m_EditorVersion` and
`m_EditorVersionWithRevision`. Its datasource projects a real editor
release and `shortRevision`, creating a second literal `version (hash)`
label, rather than the package registry JSON in the historical local
`Packages/manifest.json` fixture. The latter does not establish pinned
editor manager or `unity3d-packages` parity.

`preview-unity-editor-pair` validates a caller-supplied exact base,
original file bytes and SHA-256, all observed stable canonical release
pairs and their canonical catalog digest, and an explicit reviewed later
version/short-revision pair. The exact current pair must also be present
once in the same catalog. It preserves all non-target bytes and line
endings, replacing just the two original value spans. Unsupported
stream/prerelease, duplicate/revision-missing, mixed current pair,
revision-only or same numeric tuple build/stream advancement, arbitrary
path and stale digest are held. The digest checks consistency only; a
caller-provided digest cannot authenticate a registry or release.

`python3 -B scripts/unity_editor_oracle.py PINNED_ROOT --binary RENOVO`
uses the actual fixed extractor, two process-local mocked datasource
requests for both label shapes, the fixed comparator and actual literal
lookup to compare the finite source observations. No external request,
provider executable, live Unity install, archive or worker is used.
The request explicitly selects a later numeric tuple; the preview is not
a general update-kind/grouping, source schedule, cache or solver engine.
The output is read-only, and ordinary editor updates/candidate staging
and recovery restoration remain held; no publication authority is
conferred. Same-tuple lookup behavior is a separate unverified scope.

The fixed source-only run succeeded: both actual identities, two
mocked datasource requests, eight primitive stability/ordering
observations, and eight literal lookup scenarios with separate
version/revision labels. This initial source-only checkpoint does
not itself establish native or full Unity compatibility; the independent
native verification follows below.

The same dedicated fresh official Rust build used for the Elm reviews
passed 654/654 selected tests (16 environment skips) and focused
all-feature Clippy with warnings denied. Exact debug CLI SHA-256
`c258a85f4aec678a9ea3b9fd407883285e10c9a22cdcd3cc3829460545f88707`.
The pinned upstream source reproduced two editor identities, two
process-local decoder requests, eight comparator cases and eight actual
lookup cases. Native paired previews matched six exact expected byte
outputs and all 13 negative controls; both artifact-complete and
executable remain false. No external Unity response or executable
editor/toolchain was used. This supersedes the earlier source-only
draft checkpoint, not external hosted or full-repository acceptance.
