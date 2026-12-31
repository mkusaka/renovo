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
