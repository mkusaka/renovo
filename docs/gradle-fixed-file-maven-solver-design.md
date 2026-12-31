# Proposed fixed independent Gradle file-only Maven ordinary solver witness

Design only, not an executable gate. The existing
[missing-leg audit](ordinary-artifact-next-gradle-solver-gap.md) and
[typed Gradle local review](gradle-local-review.md) are unchanged.
No distribution downloaded, no JVM/Gradle/worker started, no source
project, external package or registry executed.

## Fixed public tool proposal and currently observed JDK identity

One fixed Gradle 8.x baseline candidate: Gradle **8.14.3** binary-only
distribution, official URL
`https://services.gradle.org/distributions/gradle-8.14.3-bin.zip`;
published SHA256
`bd71102213493060956ec229d946beee57158dbd89d0e62b91bca0fa2c5f3531`.
The official [distribution listing](https://services.gradle.org/distributions/)
lists 131.03M (rounded; the exact byte count is not yet observed).
The official [release checksums](https://gradle.org/release-checksums/)
also list the corresponding wrapper JAR identity
`7d3a4ac4de1c32b59bc6a4eb8ecb8e612ccd0cf1ae1e99f66902da64df296172`.
No wrapper is needed for this independent Gradle distribution probe;
the pinned upstream command and actual distribution are distinct.
This older stable 8.x baseline is deliberately a finite compatibility
cell near the existing XML 1.3 fixture, not a claim about latest Gradle.

The official [Java compatibility matrix](https://docs.gradle.org/current/userguide/compatibility.html)
lists Java 21 for running Gradle 8.5 and later compatible versions.
The existing local Debian OpenJDK image was inspected as **files only**:

- release metadata: Java 21.0.13.1, runtime
  `21.0.13.1+2-1-deb13u1-Debian`, x86_64; release file SHA
  `7c62f38a96da5ad023e5884844cf1b64b05d01b346065ae234d3b330995a7a11`;
- java launcher SHA
  `4b384afb65f3d79edb5b8d0a089e7d50073c954e7a0b2775fc4c47ca50355d70`;
- lib/modules 141124896 bytes, SHA
  `04c6a3549da9ce4b86d5c84c786709531dec5cb1f28389b719ec64bd75e023ac`;
- JVM library SHA
  `62f54c53f8befe1cb98609dbca52fd70088f86656ccbcbb8d76328af1b7e6eea`;
  libjava SHA
  `833614dbd7adf9dacc133931f95f223106bc758f5f6ad5568aaf39c69ce17feb`.

A sorted compact JSON inventory of that local JDK tree (regular files
as relative-name/type/size/SHA; links as relative-name/type/link text)
contains 180 entries including 96 symlinks, 26 absolute link targets.
Its SHA256 is
`564992ebf626b8ad4061c616a8bac636903bf4369e95dcb5ace088eea97cd9d2`.
This pins the observed tree, not the contents of external symlink
targets or the official package archive provenance. Before execution,
an operator-approved runtime must bind those dependency/target bytes
or supply a separately fixed official JDK distribution/image with
verified archive identity and exact Java build/version. The local
launcher is not an authorization to use it in an insufficiently
isolated environment. Actual Gradle archive download, byte count,
extracted inventory, JDK provenance and runtime versions remain pending.

## Proposed isolated fixture and actual data comparison

The existing `tests/support/gradle_verification.json` provides
exact catalog before/after, eight approved inert manifest-only JAR
and POM bytes with checksum/coordinate binding, and original exact
verification XML. Preserve that capture and existing `gradle_oracle.py`
behavior; do not overwrite it with future actual output.

1. Separately authorize the already published fixed distribution
   archive and verified JDK runtime. No host installation; private
   bounded extraction with validated regular members/path/mode/size
   and actual version check in the approved execution environment.
   If the existing host cannot supply supported closed isolation,
   require an explicitly operator-provisioned fixed runtime/image;
   do not weaken the environment.
2. Create a fresh independent synthetic project, only self-authored
   ordinary build/settings metadata using built-in configurations,
   two version-catalog aliases/dependency literals referencing exactly
   the existing org.example:alpha/widget coordinates. Admit only one
   local Maven-directory repository populated by the exact eight
   inert fixture files; no plugin repository, external include,
   init script, buildSrc, installed artifact, real project, or package
   code import/execute. Repository and tools stay read-only, writable
   scratch Gradle home/project separate, external network absent.
   Existing unrelated old XML `other` entry is a retained metadata
   row, not an independently supplied third resolved package.
3. Before/after separately capture actual Gradle dependency resolution
   and verification XML using the upstream intended
   write-verification-metadata sha256/dependencies operation on that
   fixed distribution with ordinary offline/no-daemon configuration.
   Do not assume no-daemon prevents a single-use JVM; all child
   processes must remain in the approved runtime limits. Preserve old
   and new selected/retained exact raw catalog/XML bytes, actual
   dependency roster, file accesses or explicit verified artifact
   metadata evidence, selected JAR/POM coordinate/version/SHA and
   metadata/signature policy values. No artifact class loading or
   compilation of dependency payloads. If the standard dependencies
   operation resolves only POM metadata and not JAR bytes, report that
   distinction; a separate fixed self-authored metadata-only file
   enumeration diagnostic requires explicit scope and is not evidence
   that the upstream command resolved full JAR bytes.
4. Repeat the same immutable state, and compare ordinary stale
   catalog/old metadata behavior and unchanged retained metadata;
   classify raw bytes and selected exact SHA rows independently. Do
   not assume Gradle rewrites existing selected old rows rather than
   appending new rows, normalizes unrelated XML, changes origin labels,
   or emits the current native-supported XML schema. Raw comparison is
   mandatory even when dependency identity matches. Current native
   predicts selected rows replaced and origin Renovo; actual Gradle
   output may differ. Do not edit actual tool output to fit the native
   parser or weaken verification. Broader raw actual format support
   needs its own reviewed design and test, with old typed contract
   preserved.

The actual solver gate succeeds only on evidence appropriate to its
exact scope; exact native consumption of the actual supported result
and the existing typed branch stage/recovery then rerun separately.
A version/format/runtime blocker is not a successful or skipped gate.
No general Gradle worker, actual source registry, unrestricted
project execution or publication is implied. All steps beyond source
design require a separate actual execution decision.

## Existing runtime provenance preflight: held before download

The observed release metadata matches the official Debian
`21.0.13.1+2-1~deb13u1` packaging version. Official exact amd64
verification-only package metadata:

| Package | Exact bytes | Published SHA256 |
|---|---:|---|
| [openjdk-21-jre-headless](https://packages.debian.org/trixie/amd64/openjdk-21-jre-headless/download) | 41995564 | `f4d7e580da7140d3d82c6a43602aed6111839c35b76ffe2dab4a09cfcbf8aa1c` |
| [openjdk-21-jdk-headless](https://packages.debian.org/trixie/amd64/openjdk-21-jdk-headless/download) | 83190360 | `25eb699c7897c0cd4c03460723c0e7d0b5a0faeb762628fce069bc452c1567d0` |

Both are from Debian's official security package repository. The
source-only [archive verifier](../scripts/gradle_fixed_tool_reference.py)
fixes these exact identities/byte bounds and the already fixed
official Gradle ZIP; it can compare separately supplied files and
inventory the checksum-verified ZIP without extraction. It does not
download, install, start, or attest installed runtime identity and
has only printed its source metadata so far.

The current local package ownership database is unavailable
(`/var/lib/dpkg/status` absent; dpkg-query does not identify the
observed Java launcher or release file). In addition, the observed
JDK tree contains a trust-store symlink
`lib/security/cacerts` pointing to `/etc/ssl/certs/java/cacerts`.
The official [JRE file list](https://packages.debian.org/trixie/amd64/openjdk-21-jre-headless/filelist)
contains the JDK-side link but neither it nor the official
[JDK file list](https://packages.debian.org/trixie/amd64/openjdk-21-jdk-headless/filelist)
contains the external target bytes. Thus the two exact archives by
themselves cannot fully establish the existing runtime provenance
including external linked files, even if every other existing JDK
file matches. This was detected from filesystem and official
metadata, before downloading approximately 125MB of verification
packages or the Gradle distribution. The current strict no-external-
unverified-target requirement holds the actual solver fixture.
No package/database/system trust changes, new environment, alternate
runtime or partial-evidence claim were made. The pinned source design
remains available for a later explicitly permitted and fully
verifiable runtime.
