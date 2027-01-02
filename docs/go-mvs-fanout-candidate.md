# Ordinary single direct Go MVS fanout source-only design

Existing ordinary MVS routes independently cover one shared indirect leaf,
a two-leaf serial chain and two simultaneous direct selections of a shared
leaf. A common unrepresented ordinary dependency shape is a direct module
that imports two distinct independent indirect leaves. New inert synthetic
fixture: Top1.0→1.1 advances its own two exact minima Middle1.0→1.1 and
Other1.0→1.1; independent unchanged direct Keep1.0 still imports Middle1.0,
so one leaf is shared and the other independently owned. Seven module tuples
capture the exact old/new source, including canonical standalone versus
multi-require descriptor shape, independent module ZIP/hash1 and go.mod hash
inventory. Same existing fixed official Go1.27.5 retained archive/executable,
metadata-only ordinary `go get -t ./...` on a clean disposable source,
file:// proxy only, read-only module list and checksums, no package build,
run, test, real project, registry/VCS, new environment or runtime install.

The proposed source comparison precomputes exact old/new canonical direct
and two-indirect blocks, module list and full selected checksum history: eight
old rows + six new rows, all previous rows retained. Independent fresh repeat
must equal exact bytes. Actual unknown shape or unsuccessful operation will
remain held; no native verifier or generalized solver design from guessed
outputs. Old leaf, one-level, shared-minimum-group and chain routes unchanged.
Source draft Python syntax passes; fixed SDK actual and native gate pending.
