# Ordinary offline distribution and contributor walkthrough

The final distribution/maintenance requirement includes ordinary install,
contributor contract, upstream tracking, and reproducible packaging
checks. This local Linux x86_64 evidence is scoped; it is not a release,
signature, deployment, cross-host reproducibility or full AC-17 decision.

From the exact reviewed checkout, build the release with the normal
locked Rust and existing CI path-remapping options (see release.md and
the preview-build step of CI). Use disposable output/scratch directories
outside the checkout and retain the reviewed local archive digest.

    python3 -B scripts/package.py --binary target/release/renovo --out "$DIST"
    python3 -B scripts/verify_preview.py --binary target/release/renovo --dist "$DIST"
    python3 -B scripts/distribution_onboarding.py --binary target/release/renovo --dist "$DIST" --arch x86_64 --approved-archive "$REVIEWED_ARCHIVE_SHA256" --scratch "$SCRATCH"
    python3 -B scripts/ordinary_contract_positive.py --binary target/release/renovo
    python3 -B scripts/upstream_refresh_replay.py
    python3 -B scripts/provider_inventory.py

The onboarding comparator uses the existing full preview verifier and
a reviewed local digest, then copies only the four expected archive
members into disposable storage. It compares the built and unpacked
binary outputs in an empty working directory outside the checkout:
version/help, fixed extraction, plan, patch, fresh extraction, fresh
empty plan. The positive contract comparator checks the documented
fixed contributor sample, two serialized edits, byte-stable plans,
and two trusted checked-in independent Python peers. It deliberately
does not run the independent negative/security boundary suite or replace
that suite's required gate. The fixed upstream replay compares archived
inventory projections and performs a disposable local inventory
regenerate/revert; the actual pinned reference is not changed.

## Actual current-main evidence

Remote main 6671e3955f02a06a652ed5143cbd8ae543544b9acb73dcc95fd28237b3cc2ac9
was rebuilt in the exact matching local tree
55ee2dc1a8c4df87e8449dd6f3c9148d44b62202014afdc5fe603a6c19efbfb6,
source tree d5f2de5cedc099485f2181a92c0bf1369348ec01620ac91958067eee3765d0c8.
Subsequent main 2c62a970 is docs-only; product source unchanged.
Official Rust1.101.0 + mold3.1.0, locked offline path-remapped release
9m49. Two independent package output directories produced identical
archive and manifest bytes; both existing preview verifier runs passed.
Archive SHA 6b974aba2177fc9f96df32d9a76536ff854f3bd1fc17e5c51218a91777b74dd8,
binary c0f68d006a450cb5db151a57e022f23a27984a241d7240216ee464673b6334d4,
SBOM 1d59528f55fa3a8ed830277b91ed6a30ae9b14df1e4890f1959fdbf355fe5a40.
Archive checksum and seven built/unpacked CLI walkthrough results
matched the fixed independent expectations and each other. The empty
working directory remained empty. Positive contract: 3 repeated plan
bytes, 2 serialized updates, 2 exact patch files, 1 empty fresh plan,
2 independent peers, 2 normal release frames. Fixed upstream inventory
4865→4869 paths, 8 reviewed changed modules and 12 affected routes;
disposable inventory revert passed, actual pin unchanged.

[Exact result manifest](ordinary-reference-evidence/current-main-6671e395-distribution-positive.json)
and [raw log archive](ordinary-reference-evidence/current-main-6671e395-distribution-positive.tar.gz)
archive SHA 6a28da866cf165072e190f4508eac3ed409b775278dce7d7487b252634fd3696,
16 byte-verified raw members. Release tarballs themselves remain
private local work products, not published or stored in Git.

Remaining ordinary distribution gap: exact release verification and
install/upgrade/rollback experience across all supported targets;
independent rebuild across hosts and final-main revalidation.
Existing hosted candidate build evidence is not replaced by a local
same-binary package-repeat. External signing, deployment and human-only
publication remain excluded, not counted passed.


## Normal upgrade and rollback, separate from failure recovery

The independent positive comparator now exercises two actual distinct
verified local previews with an explicit reviewed archive/binary digest
for each; each revision's original Git documentation, help, lock and
fixture bytes are used. It copies only expected verified package members
to temporary storage and uses a private same-directory regular-file
replacement for the illustrative executable install, upgrade and
rollback. This does not install into the OS, change PATH or execute
failure/recovery cases. Each phase independently runs the seven
normal contributor walkthrough commands outside the checkout.

    python3 -B scripts/distribution_switch_positive.py --old-revision "$OLD_LOCAL_GIT_REV" --old-binary "$OLD_BINARY" --old-dist "$OLD_DIST" --old-receipt "$OLD_RECEIPT" --old-approved-archive "$OLD_ARCHIVE_SHA" --old-approved-binary "$OLD_BINARY_SHA" --new-revision "$NEW_LOCAL_GIT_REV" --new-binary "$NEW_BINARY" --new-dist "$NEW_DIST" --new-receipt "$NEW_RECEIPT" --new-approved-archive "$NEW_ARCHIVE_SHA" --new-approved-binary "$NEW_BINARY_SHA" --arch x86_64 --scratch "$SCRATCH"

Actual ordinary comparison: old exact local 381e2a4f (remote main
6671e395), new local 751b3928 (candidate exact production tree
010fd254ef7ae815ebd454f5eb92abc05b46fe538708acace720a4d4e3e7d9ba).
Two path-remapped existing-verifier-approved x86_64 previews:
old binary c0f68d006a450cb5db151a57e022f23a27984a241d7240216ee464673b6334d4
and archive 6b974aba2177fc9f96df32d9a76536ff854f3bd1fc17e5c51218a91777b74dd8,
new binary c1c55b146046879700943dbeb042d6f2291786bb730fa08e849efb4ca640e601
and archive 4db670817648ba4dafdfb4688583b8459c08ae3dda46920d34d13b6c26cf6afc.
All 21 normal walkthrough steps passed with exact built/unpacked
output and independent expected values; install and final rollback
same original binary bytes, both source archives/receipts unchanged,
external operations zero. [Raw comparison](ordinary-reference-evidence/current-preview-751b3928-normal-switch.json)
SHA 7305955ed98c3fbcad0b9efaa244b4ecee6f03a2ac1a40fff7912a8668a4957d.
Normal local continuity evidence only: no actual distribution, signing,
cross-host/target, failure-injection/recovery or production authority claim.
Final AC-17/other requirements remain open.
