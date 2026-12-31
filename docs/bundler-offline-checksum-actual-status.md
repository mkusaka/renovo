# Actual ordinary Bundler fixture: offline checksum mode remains open

Existing fixed hosted rootless fixture candidate `471cb8` failed;
source-only failure diagnostic later exposed `local_image_inspect`.
Strict full content ID comparison across bare/prefixed Podman metadata
spellings was implemented in `981a8364`. Actual CI #307 then progressed
past image identity and failed **paired_before_lock** with
`offline_source_unavailable`, status 17. The other 11 ordinary worker
tests passed. This new synthetic exact checksum test is still failing.

Independent official upstream source inspection of
[ruby/ruby lib/bundler/cli/lock.rb](https://github.com/ruby/ruby/blob/master/lib/bundler/cli/lock.rb)
and [definition.rb](https://github.com/ruby/ruby/blob/master/lib/bundler/definition.rb)
found a likely explanation: the dedicated add-checksums path resolves
checksums before the regular local/remote option is applied;
definition.add_checksums enters setup_domain with explicit
add_checksums and that domain marks sources remote. Normal
[bundle lock --local documentation](https://bundler.io/v2.4/man/bundle-lock.1.html)
describes the local cached resolver, which is a distinct code path.
The exact hosted Bundler version has **not** been captured on failure
yet, so this source correspondence is a supported hypothesis, not a
confirmed diagnosis of the exact installed release.

No existing no-network fixture mode, checksum flag, archive identity,
rootless/runtime restriction or assertion is changed. Do not treat
a plain lock with missing checksums as equivalent success. The narrow
diagnostic follow-up includes the bounded already-observed Bundler
version on subsequent failure (no additional command). If the precise
host release confirms this incompatibility, the existing exact
checksum fixture remains unavailable under its current closed source
authority. A distinct independently approved local synthetic file
source could be evaluated separately as another mode, not a fallback
or evidence of success for the existing exact fixture. No network,
package install/build, or actual registry is introduced.
