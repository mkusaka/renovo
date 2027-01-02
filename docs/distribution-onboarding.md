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
