# Distinct official portable JDK candidate for the Gradle ordinary witness

The observed local Debian runtime has a recorded provenance hold. This
candidate is **not** that exact Debian identity and cannot retroactively
satisfy its external linked-file provenance. It is a possible separate
fixed archive-only tool for the independent Gradle solver comparison,
subject to actual authorization, capacity and approved same existing
isolation. No new environment or user/CI setting is involved.

Amazon Corretto **21.0.13.1.2** Linux x64 standalone JDK tarball:
[official exact release](https://github.com/corretto/corretto-21/releases/tag/21.0.13.1.2)
publishes SHA256
`2aaa2a9a43143b20ff0b28c8d0da27407b97dc40b160d9a2f60a26965815e948`.
The exact public URL is
`https://corretto.aws/downloads/resources/21.0.13.1.2/amazon-corretto-21.0.13.1.2-linux-x64.tar.gz`;
metadata-only HTTPS HEAD observed final 200 and **209273107 bytes**,
not an actual artifact download or verified body. The official
[release changelog](https://github.com/corretto/corretto-21/blob/21.0.13.1.2/CHANGELOG.md)
identifies its OpenJDK baseline 21.0.13.1+2.

The exact tagged primary [universal tar packaging source](https://github.com/corretto/corretto-21/blob/21.0.13.1.2/installers/linux/universal/tar/build.gradle)
blob `b084496a0012b449fe98310534c90215e77ceed5`
configures a built-in cacerts file from its prebuilt input and archives
the built JDK image's lib directory. This supports the standalone
bundled-trust candidate, distinct from package-manager/system-trust
installations. Actual archive trust member regular bytes and all
internal links must still pass independent inventory. No external
unverified target is accepted. Archive provenance alone does not certify
host native system library bytes or the execution environment.

The source-only [archive verifier](../scripts/gradle_fixed_tool_reference.py)
now includes this exact distinct option and can inventory a separately
supplied checksum-exact archive, whole relative member identity/hash/
mode, bounded size and links, and regular trust-store/java/release/
runtime-module/JVM files. It does not extract, download, start,
install or modify an environment.

Disk: the Gradle official bin ZIP is 131.03M rounded; together the
two compressed archives need approximately 347 MB before expansion.
Metadata inspection observed /tmp ~291 MiB free while the existing
A heavy build runs; workspace ~157 MiB free. This is insufficient
for both artifacts and safely extracted private runtime/project.
A new heavy allocation and adequate preflight capacity are necessary.
The exact Gradle HEAD redirection was observed; final exact size
was not obtained before timeout, therefore retain 160 MiB download
cap and fixed published checksum. No alternate download, provider
or current runtime substitution is attempted.

## Actual archive verification and current runtime hold

Both exact published archives were retrieved in the allocated private
workspace with sufficient measured temporary capacity and verified
before any extraction/tool startup. Corretto size 209273107 bytes
and published SHA matched; complete archive inventory 548 entries
(364734414 expanded regular bytes), **zero external links**, archive
bundled regular trust-store SHA
`ce2b36ad796fbb766e2bb9d8fea2cabb4d3d4b383f31c474a2be5f92244fc572`.
Portable java/member inventory
[actual record](../tests/support/gradle_corretto_portable.archive-reference.json):
inventory SHA256
`f0a417bdb4211c6df8f348d241c27509002664cfb1e2a4901c4c5543bfac24eb`,
launcher SHA
`9cc02e6549ee5d567dfa660079b31cec5e77a057f0bb68d8b9e0f4de375d2da8`,
modules SHA
`ff453b49a7c950cd742a94851c52b2df970fcd2e5f527e6d234fb67ea0bd8c5c`,
JVM SHA
`284d80b0923bb8146052be53ce5afde1189dcef3f3dfffdbe332ccf39a19da95`.

Gradle 8.14.3 exact 137393837 bytes and published archive checksum
matched, 317 regular archive files, 152102377 expanded bytes,
inventory SHA
`e8abf334ae816d2cc4eb753e1f5548621b3b7fb350210497366f4afd51c0c761`;
[actual Gradle archive record](../tests/support/gradle_8_14_3.archive-reference.json).
Verified private extraction preserved the fixed portable Java and trust
files and all resolved JDK links within the archive root. The synthetic
file-only fixture was materialized, its eight inert payloads checked.
No JVM or Gradle started during these steps.

The existing private namespace/mount isolation preflight was attempted
in preflight-only mode, before any tool launch. It returned
`status=1, phase=isolation`. The initial wrapper did not preserve the
specific cause; no inference is made about the cause. The source-only
runtime draft and subsequent bounded diagnostic classification are
retained but not validated. The actual Gradle solver is **unmet**.
No isolation restriction bypass, altered host setting or fallback
runtime was attempted, no package execution, no remote access during
fixture execution, no JVM/Gradle launch. The original Debian runtime
identity hold also remains separate. Archive verification success is
not a solver success.
