# Ordinary Go fanout recovery after workspace loss

This independent recovery branch starts from remote accepted main dfe853be.
The existing initial fanout source fixture remains byte-identical (11,707
bytes, SHA256 b9a4f08681658f526ac2f88c95bbb12f3847287caa506eb8d369ba0870765369).
The earlier unintegrated successive fanout work (previous source c04fe680,
previous native tested 63f95a1d) and selective fanout source-only draft
71e917ee were lost with the scratch workspace. These are reconstructed
source-only changes, not recovered prior outputs or a newly verified pass.

Successive: exact prior captured source after-state old14, Top/Middle/Other
1.1→1.2, unchanged Keep1.0 with historical Middle1.0 minimum, new20 digest
rows; 10 source history tuples and 8 current transaction tuples. Earlier
actual raw source SHA 771145960a07954b1d45c4b47e2ce7ff538388ef3dcff232a75f7160c3fbaf90
is historical evidence only. A fresh fixed SDK source replay is required.
Selective: new Top1.0→1.1, Middle1.0→1.1, Other1.0 and Keep1.0 unchanged;
expected old8→12 rows, 6 exact receipt tuples, source not yet observed.

Both comparison scripts retain fixed Go1.27.5 archive/executable identity
and existing metadata-only local synthetic file:// recipe. No package
build/run/test, external registry/network, real project or settings change.
Current fixed SDK is absent after workspace loss. No SDK or native replay
has run in this recovery tree. Await supervisor's same-environment restoration
and serial allocation before actual comparison. Old held/unsupported scopes
unchanged; no fallback or new runtime.

Reconstructed previous verified successive native logic is confined to
`src/lockfile/go_sums/mvs/fanout.rs`: canonical source history retained,
7 selected + optional 1 historical minimum receipts, minimum matches both
existing source rows, 3 genuinely new selected tuples append6. Independent
previous comparison script reconstituted with historical raw digest as a
strict expected value (not accepted as observation). Fresh source fixture
and unit regression are still required before native execution. No selective
native change prior to its first actual source observation. Old routes,
local publication/recovery boundaries and generic authority unchanged.

Same existing environment fixed official SDK restoration approved and
completed: exact official `go1.27.5.linux-amd64.tar.gz`, 70,771,336 bytes,
SHA256 `174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91`,
rooted regular files/directories and bounded archive extraction only;
archived `go/bin/go` member/restored SHA256
`309fc42328fbde1e2e57f9f464c0114f7c2a87cd9096c054ea7fb258894168c9`,
version `go1.27.5 linux/amd64` exact. No package source comparison or native
build executed at this checkpoint, and SDK restoration is not feature acceptance.

Fresh same-environment source comparisons completed after exact SDK recovery,
one execution each, exit0. Successive reconstructed source capture raw
15,328 bytes SHA256 `771145960a07954b1d45c4b47e2ce7ff538388ef3dcff232a75f7160c3fbaf90`
**equals historical actual raw checksum exactly** (not merely reused bytes).
Old fourteen and new twenty rows, current receipt8, old/new2 plus unchanged
repeat1. New selective first actual capture raw10,926 bytes SHA256
`b9112365fbb3b87823c5e2565c1811fa9db9c9c617730fc88837b8fffc3e215f`.
Old mod/sum `d4f19a031c4d17083621343feff04306d7d4e3a31449ea5f6e7107c7b60e4b76`
/ `c5485c456715537db984e2a25c7e7f95d996b7ba0919d3b688a3be4816bb27ed`;
new+repeat `68d23a007e7b1eb8976a2f2cf2631f61a59cee8334c4c93e73ce5a56886f8e`
/ `fc38ff3c2ec526ad177c3b6e27a6ac730864acb3200291f28c8d5ca84ad10d47`.
Selective old8→12 exact checksum rows, Middle raised, Other unchanged, six
receipts. Both source phases old/new2 and fresh repeat1 complete, selected
list/download/verify exact. No native build or candidate Git lifecycle yet
in this recovered tree; earlier verified native result remains separate.

Selective native source-only finite extension: one or two indirect leaves
strictly rise, none decrease, an unchanged leaf keeps its selected owner's
exact original lower requirement, no inferred graph edges. Exact current
selected/minimum roster derived from actual changed count, only newly
selected tuples append two checksums each. Measured selective8→12 and prior
initial8→14/successive14→20 output remain separate; same existing sealed
fanout local authority, no new mode or generic publication widening. Fresh
fixed-capture unit cases and independent actual SDK/SDK-free lifecycle
comparators both formats prepared. Native build/formatter/Clippy not yet run
in recovered environment; no feature green until allocated fresh gate.
