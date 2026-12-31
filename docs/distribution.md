# Preview distribution

Renovo is an experimental command-line planner. The candidate workflow builds and tests Linux previews on two native GitHub-hosted runners. This matrix describes release evidence for the Renovo executable. Package-manager capabilities are covered in the [planner guide](planner.md).

| Target or channel | Preview support |
| --- | --- |
| Linux x86-64 (`x86_64`, glibc) | Native build and extracted-executable tests on `ubuntu-24.04`. Manual dispatch artifact `renovo-linux-x86_64`. |
| Linux ARM64 (`aarch64`, glibc) | Native build and extracted-executable tests on `ubuntu-24.04-arm`. Manual dispatch artifact `renovo-linux-aarch64`. |
| Other Linux architectures, musl, macOS, Windows | Outside the candidate matrix. There are no corresponding archives or native candidate checks. |
| Source checkout | Build with the locked Rust workspace and mold on Linux. The candidate workflow uses stable upstream Rust. See the [development quick start](../README.md#try-it). |
| GitHub Actions | Main push builds log test and package evidence. An approved manual main dispatch can upload both artifacts for seven days and produce signed provenance. |
| GitHub Releases, crates.io and OS package repositories | No publication through the candidate workflow. The Cargo package sets `publish = false`. |

The native runner results cover those runner images and the checks at the reviewed commit. Inspect each binary's loader requirements with `scripts/abi.py` and test the selected executable on the intended host before deployment. Activation and sandbox checks have separate Linux filesystem and runtime prerequisites. See the [ELF requirements](release.md#offline-elf-requirements) and [sandbox guide](sandbox.md).

## Verify the current preview

Independently identify the full commit at main and the corresponding Actions run. Check the [candidate workflow history](https://github.com/mkusaka/renovo/actions/workflows/candidate.yml). Run these commands from the reviewed checkout with a trusted GitHub CLI on PATH and Actions read access.

For a main push run, validate the two native jobs.

```sh
python3 -B scripts/candidate_jobs.py "$REVISION" "$PUSH_RUN"
```

Find the `Verify packaged Linux executable` step on each architecture. It compares the executable, archive and checksum manifest with a frozen rebuild on the same runner. Record the schema 1 receipt with `arch`, `archive_sha256`, `binary_sha256` and `sbom_sha256`. The two native binaries have separate digests and use the same reviewed Cargo lock inventory. This evidence is available without an uploaded artifact.

If a reviewed manual dispatch exists for the revision, keep the two artifacts in separate directories named `renovo-linux-x86_64` and `renovo-linux-aarch64` under `$CANDIDATES`. Each must contain the original `renovo.tar.gz` and `SHA256SUMS`. Independently retrieve the pair JSON from the final pair check and the native package receipts from their respective job logs. Keep these inputs outside the checkout. Use the previously approved pair digest and the exact dispatch run.

```sh
python3 -B scripts/review_dispatch.py "$CANDIDATES" "$REVISION" "$DISPATCH_RUN" \
  --approved-pair "$PAIR_DIGEST" \
  --build-receipts "$X86_RECEIPT" "$ARM_RECEIPT" < "$REVIEWED_SUMMARY"
```

The review authenticates both archives, checks the hosted job history and signing attempt, and compares the archive, executable and lock inventory digests. It runs neither executable. See [reviewing a signed pair](release.md#review-a-signed-pair) for the individual archive verifier and [dispatch review](release.md#review-a-downloaded-dispatch-end-to-end) for receipt handling.

To check an unsigned package from a trusted local release build, apply the [candidate workflow's compiler path remaps](../.github/workflows/candidate.yml) when compiling. Keep that toolchain on PATH so the verifier can resolve its sysroot. Use the reviewed packager and specify the actual Linux architecture.

```sh
python3 -B scripts/package.py
python3 -B scripts/verify_preview.py --arch x86_64
python3 -B scripts/abi.py --binary target/release/renovo
```

Use `aarch64` on that target. The archive contains `renovo`, `LICENSE`, `README.md` and `bom.cdx.json`. The local verification checks the checksum, layout, embedded bytes and architecture. The CycloneDX file inventories the workspace lockfile, including development and target-specific dependencies. Signed provenance comes from the separate manual dispatch.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| A successful candidate run shows no downloadable artifacts | Check whether the event is a main push or a manual dispatch. Push builds keep their package receipts in the logs. A dispatch download can expire after seven days. |
| A pair or provenance check fails | Recheck the independently reviewed full revision, main ref, signer workflow, original archive bytes and signing attempt. A verification rerun can reuse a complete signing attempt. Keep both architectures from the same reviewed signing attempt. |
| The verifier refuses the input tree or checkout | Use a full, dedicated, clean checkout at the exact reviewed commit and private artifact directories outside it. Keep both files regular and preserve the architecture directory names. Remove symlinks from the input paths and use the original archive instead of repacking. |
| The executable fails to start | Compare the host architecture and the package receipt. Inspect the native binary with GNU `readelf` through `scripts/abi.py`. Check its reported glibc version and `DT_RELR` requirements against the intended loader. |
| `renovo --version` gives the same value for two builds | Record the full reviewed revision and executable SHA-256 separately. The flag prints the Cargo package version. |
| `plan` returns diagnostics or no proposed job | Check `renovo --help` and try `renovo plan < fixtures/mixed.json` from the checkout with a verified executable on PATH. Then check the snapshot, release map and supported rules in the planner guide. Keep private snapshots and report contents out of public logs. |
| Promotion stops on updated main, pending checks or changed receipts | Repeat the exact-revision review and obtain matching approval before retrying. For an interrupted local switch, inspect `current` and its executable digest first. Use the [recovery guide](recovery.md) to decide whether to retry or roll back. |

A signed preview verifies the builder and source identity. Deployment also requires independently reviewed policy and limits, shadow evidence, runtime checks and operator approval. Activation updates the selection for future launches. Restart existing processes separately using the approved configuration and selected executable. See the [activation procedure](release.md#activate-and-roll-back-a-linux-executable).
