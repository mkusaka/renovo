# Security boundaries and evidence

The planner works on snapshots. Treat the repository, release data and future worker output as untrusted. Only the supervisor may choose an image, bind a job to a proxy, resolve administrator policy or supply a credential. A serialized job is a plan and cannot authenticate a caller. Keep real secrets out of snapshots, worker input, arguments, manifests and test fixtures. Only trusted supervisor processes may receive credentials over their dedicated private input pipes. Reports can include repository-controlled strings.

The HTTPS metadata gateway and offline container runner are separate library components. No live broker, registry transport, sandboxed package installation or SCM write path is approved for production use.

| ID | Required property | Evidence in this revision | Open verification or implementation |
| --- | --- | --- | --- |
| SEC-01 | Workers never receive real credentials | Jobs have no credential fields. The HTTPS transport writes the bearer header to a private curl input pipe. | Repeat the synthetic environment, response and log checks on deployment hosts. |
| SEC-02 | Workers cannot write to SCM | Manifest validation and PR reconciliation return data only. | Isolate publisher credentials, enforce branch policy and compare the current head on write. |
| SEC-03 | Each job can use only its grants | RegistryGateway checks repository, workspace, manager, data source and package membership. Two-process delivery uses an unnamed one-shot socket. | Authenticate each job channel and verify the administrator-supplied package to endpoint mapping. |
| SEC-04 | Credentials reach only approved destinations | Exact canonical HTTPS URL and GET only. Curl disables redirects and ambient proxy settings and uses system TLS trust. | Enforce network-level destination restrictions and verify real registry deployments. |
| SEC-05 | Writable workspaces are private | Jobs partition by manager and manifest parent. The probe requests a private temporary directory and no host bind mounts. | Hosted overlap probes check two running IDs and private writes. Repeat on each target runner and keep shared resolution opt-in. |
| SEC-06 | Worker egress must traverse the proxy | Offline launch arguments disable networking and inherited HTTP proxy variables. | Exercise runtime network denial, then verify a dedicated proxy-only channel for connected jobs. |
| SEC-07 | Repository rules cannot expand authority | Registry grants are caller inputs separate from package rules. | Enforce policy intersection in the trusted supervisor before issuing grants. |
| SEC-08 | Authorization ends with the job | Each read checks a monotonic deadline. TLS tests with delayed responses cover revocation and expiry during a request. | Tie cleanup to completion, cancellation and crashes. Verify remote token invalidation separately. |
| SEC-09 | Grouping never unions permissions | Unit tests split one group across npm and Bundler jobs, including a shared directory. | Verify independent grants throughout execution and patch collection. |
| SEC-10 | Private caches respect authorization boundaries | The probe attaches no shared package cache. | Partition any future private cache by effective access scope and verify isolation after policy changes. |

See [the offline sandbox assumptions](sandbox.md), [job and proxy tests](../src/isolation.rs) and [launch specification tests](../src/sandbox.rs). Mock and argument tests establish local behavior only. Record runtime evidence against a pinned build and provisioned runner before enabling connected jobs.

## HTTPS metadata gateway

A trusted supervisor supplies the repository identity, validated job, exact administrator grant, deadline and single bearer credential. It must decide which endpoint belongs to each package. It must never copy a repository-supplied URL into the grant. Calling `RegistryGateway::releases` consumes the grant. The fixed curl command ignores user configuration, verifies HTTPS, accepts no client headers, follows no redirects and bounds time and response size. It expects one complete JSON response, passes parsed release names to the supervisor and discards raw data. The broker must trust the registry endpoint. Literal reflection checks do not guarantee removal of arbitrary encoded secrets.

The lower-level `ReadProxy` enforces the same manager and package route
checks for trusted transport implementations. Its first matching request
takes the credential before invoking the transport, so neither success nor
an HTTP 401 can authorize another attempt. A different URL never reaches
the transport. If a package has multiple data sources in one job, use
`RegistryGateway` with an explicit administrator-approved data source.
A fresh attempt requires a fresh grant.

This API supports one bearer-authenticated metadata GET. It is not a transparent proxy for package-manager traffic, multi-page results or registry challenge exchanges. It assumes a trusted system curl installation. An isolated job never chooses curl arguments or an alternate certificate authority.

Run the optional TLS tests on Linux with system curl, Python 3 and OpenSSL installed.

```sh
cargo test --locked --lib loopback_metadata_auth_and_redirect_denial -- --ignored
```

Each test starts a temporary loopback server with a disposable certificate.
One checks anonymous and synthetic authenticated requests plus redirect denial.
Another transfers the worker socket to a real child with a cleared
environment. It sends the fixed request line and accepts only the exact
version array. The server requires the synthetic bearer header and includes
an extra field that the child must never receive. The custom CA is scoped
to a test-only curl command. Production gateways keep system TLS trust.

The cancellation case waits until a child queues its complete request,
then revokes the lease before broker admission. The child must receive
no bytes. A subsequent authorized request to the same fixture fails if the
cancelled path was reached. This checks pre-admission revocation. An
in-flight upstream request can still complete after revocation.

A separate test holds the synthetic TLS response after the server has
accepted its bearer header. It releases that response only after explicit
revocation or expiration of the grant. Both broker attempts must fail and
the worker socket must reach EOF without delivering even a partial JSON
response. This exercises cancellation before any result bytes have been
written. Revocation cannot recall bytes already delivered or queued for
delivery, or revoke the upstream credential itself.

## One-shot supervisor lookup

`isolation::lookup::run` consumes one request from a private reader. Send a fresh request for each package. The trusted supervisor supplies the independently authorized scope, endpoint and authentication mode. Never accept a complete request from a repository, package script or worker. Matching fields check consistency, not the identity of the submitting process. Bind the invocation to one job and enforce external destination policy at the supervisor boundary.

Example public lookup input:

```json
{
  "job": {
    "repository": "owner/repo",
    "workspace": "web",
    "manager": "npm",
    "datasource": "npm",
    "package": "semver"
  },
  "grant": {
    "scope": {
      "repository": "owner/repo",
      "workspace": "web",
      "manager": "npm",
      "datasource": "npm",
      "package": "semver"
    },
    "endpoint": "https://registry.npmjs.org/semver",
    "mode": "public",
    "ttl_seconds": 20
  }
}
```

For the public mode, omit `bearer`. For a private read, set `grant.mode` to `bearer` and provide a top-level `bearer` string only through trusted, private stdin. Never pass it in arguments, environment variables, repository files or test logs. Use an unescaped ASCII bearer value of up to 4096 bytes. The reader owns a fixed zeroizing 64 KiB payload buffer. The upstream producer, OS pipes and curl have separate memory lifetimes. The TTL is 1 to 30 seconds from the start of the read. The caller must also enforce a timeout on its own pipe.

A successful call returns only a planner release map, for example `{"npm:semver":["1.2.3"]}`. The caller must ensure endpoint completeness before combining the map with a snapshot. Authentication failures and rejected or incomplete requests must remain missing lookups. Never convert them into empty release lists.

### Manager and datasource policy

The one-shot lookup and the job-bound registry gateway share a closed
[route list](../src/isolation/lookup.rs). Rust generates both the matcher
and its audit list from the same literal pairs and rejects duplicate
patterns during compilation. A match permits only the named combination.
For example, Docker access for a GitHub Actions job does not authorize an
npm job to read Docker metadata. Repository configuration cannot add routes.

The [matrix test](../tests/lookup_matrix.rs) re-extracts the checked-in
provider fixtures and requires an exact match against this policy. It adds
secondary routes for Galaxy roles, GitHub Actions images and hosted runner labels, Deno
npm imports, Terraform providers, and the runtime sources supported by
asdf, mise and proto. For each release, both public and synthetic bearer
requests are checked without a live transport. A mismatch in repository,
workspace, manager, datasource or package must be rejected. Add an extraction
case and review its corresponding route whenever the supported set changes.

`lookup::check` validates a request without opening a connection. It issues
no reusable permission. Each actual request repeats the checks. The transport
also validates supported package identity fields when present in registry
metadata. Absence of an identity field does not authenticate a response.
The administrator must still bind every endpoint to its authorized package.

Matching job and grant strings alone cannot authorize a malformed repository
path. The registry gateway and the lookup command check Git path syntax and
reject whitespace-only components before resolving a handle or using a
transport. Git metadata aliases such as `.GiT.` are reserved. The lookup
command applies the same policy to workspace paths, permitting `.` only
as the root workspace. Paths such as `.github` and `.gitmodules` remain valid.

### Check one route before provisioning a credential

Run `renovo lookup --check-route` on a trusted private pipe containing
only the `job` and `grant` objects shown above. Set `grant.mode` to
`public` or `bearer`. Omit the `bearer` field altogether, including for
bearer mode. Never provide a token, secret handle or approval file.
The same 64 KiB envelope limit, five scope fields, manager and datasource
pair, endpoint restrictions, package identity checks and TTL apply as for
`lookup`. On Linux the same launcher checks apply before reading input.

Success prints only `{"routes_checked":1}`. Failure prints a fixed error
without a count. This path neither provisions nor consumes a grant. It
opens no credential file, starts no child process and sends no request.
It cannot verify token privileges, endpoint ownership or registry state.
Use a fresh authorized request for live access. The separate
`private-artifacts --check-scopes` command reads bound credentials and
consumes an inspection approval.

### npm, RubyGems and crates.io metadata paths

For these registries the proxy checks the datasource and package against the
metadata path on the known registry hosts before resolving a bearer or
opening a connection. A job for `@example/demo` may use
`https://registry.npmjs.org/@example%2fdemo`. The path matcher also
recognizes `%2F`, a literal slash and an encoded leading `%40`. Each
grant still authorizes one exact URL. A grant for `rake` on
`rubygems.org` or `api.rubygems.org` requires
`/api/v1/versions/rake.json`. The versions array does not have to name
the gem, so the path is part of its identity.

On `crates.io` the `crate` datasource may read `/api/v1/crates/demo` or
`/api/v1/crates/demo/versions` for the crate `demo`. These metadata routes
are separate from the credential-free, version-specific receipt command.

All datasources must respect these registry assignments, including Docker.
Cross-registry substitutions, nondefault ports on these hosts, tarballs
and paths for other packages fail the check. A custom mirror still needs
an explicit operator grant for its exact URL. The proxy cannot infer a
mirror's package layout. These checks do not grant access to a registry.

### Qualified Docker image grants

For Docker images with a registry host, Renovo reserves the `/v2/` prefix
for Distribution tag lists and Docker Hub's separate metadata API.
For example, `images.example.invalid:5443/team/base`
requires `https://images.example.invalid:5443/v2/team/base/tags/list` on that
route. The host, port and repository path must match before resolving a
credential. The registry must return a single page with exactly `name`
and `tags`. The name must be `team/base`, and the tags must be an array
of strings or null. The planner retains the full image name and tag order.
A bare name cannot claim a `library/` alias on this route.

On `hub.docker.com` use the [Docker Hub API](https://docs.docker.com/reference/api/hub/latest/)
route `/v2/namespaces/team/repositories/base/tags` or the compatibility
route `/v2/repositories/team/base/tags/`. Both accept only the matching
`docker.io/team/base` or `team/base` image. Single-component image names
use the `library` namespace. The broker rejects a nonstandard Hub port,
a different registry, a different namespace or a different repository.
A Hub response must carry a complete `results` array. A non-null next
or previous page link or a count mismatch rejects the entire result.
Distribution and Hub pages must be JSON objects. Positional arrays
and duplicate fields, including escaped aliases of a Hub row's `name`,
are rejected.

These rules apply to both public and bearer grants. Only the Docker
datasource may use `hub.docker.com`, `registry-1.docker.io` or `quay.io`.
Use HTTPS on the default port and the exact hostname. On these origins
an unrecognized path cannot act as a custom metadata feed.

For Distribution lookups on `quay.io` and `registry-1.docker.io`, even
an unqualified image must match the repository in
`/v2/<repository>/tags/list`. For example, `team/demo` matches
`/v2/team/demo/tags/list`. Docker Hub's Distribution host also accepts
`/v2/library/demo/tags/list` for `demo`. The response must use the exact
wire repository in `name` (`library/demo` in that example), with `tags`
as strings or null. A missing identity, an alternative library prefix
or a Hub-style result fails both public and bearer reads.
Explicitly approved custom mirrors on other hosts
retain their own paths. Configure the exact approved registry.
The broker never rewrites an endpoint, follows a redirect or requests a
token from a challenge URL. Supply a short-lived bearer scoped to the
approved repository. A 401 ends the attempt and consumes the lease.

### Public Quay tag lookup

For Docker, one-shot lookup permits a query only on the exact active
first-page operation for an approved public Quay image. For example,
`quay.io/team/base` requires this endpoint.

```text
https://quay.io/api/v1/repository/team/base/tag/?limit=100&page=1&onlyActiveTags=true
```

The grant must name that URL exactly. The supervisor checks the Docker
datasource, registry, namespace, repository, path, query order and values.
Bearer grants and private proxy leases reject all query strings. The public
route sends no credential and permits no second request. A response needs
an explicit `has_additional: false`, at most 100 tag rows, and page 1 if
the page number is present. A partial page fails the lookup. The offline
inventory parser still accepts individual pages for caller-managed replay.

### Docker response headers and authentication challenges

The broker asks curl to include Docker response headers in its private
buffer. The headers share the 16 MiB response limit and have a separate
64 KiB ceiling. Only a single 200 response may supply tags. A link,
partial range, trailer announcement, authentication challenge, conflicting
framing or inconsistent declared size rejects the entire result. Curl
handles chunk decoding. Only the parsed release names leave the broker.
The [offline transport tests](../src/isolation/docker.rs) exercise this
boundary without opening a socket.

A challenge identifies a potential second service. Its realm, service
and scope are registry input. They cannot authorize another request or
justify forwarding the registry credential. Supporting a token exchange
would require a separate operator-approved HTTPS issuer, audience and
repository pull scope, an independent issuer credential, and an explicit
bound on attempts and lifetime within the existing lease. The current
one-request policy grants none of these. Provision a repository-scoped
bearer in the broker before starting the job.

### Optional public metadata check

On an isolated CI runner with direct HTTPS egress to registry.npmjs.org,
run the following command. This opt-in test invokes the actual lookup CLI
for one public package, picocolors, without credentials. It checks for one
normalized release map containing version 1.1.1. It does not follow links,
fetch tarballs, install packages, or contact a private registry.

```sh
cargo test --locked --test lookup_matrix live_public_picocolors_metadata -- --ignored
```

The check needs system curl and a working trust store. A network requiring
an ambient HTTP proxy cannot run it under the direct-transport policy.
A passing sample gives no evidence of registry-wide availability, private
grant revocation or pagination completeness.

## Private metadata channel on Unix

`isolation::channel::bind` consumes a scoped RegistryGateway. The controller
retains the broker endpoint and revocation handle, and transfers only the
worker descriptor to a specific child. A separate pair is created for every
authorized request. No globally addressable listener, URL, token, header,
or credential selector appears in the worker protocol. The worker writes
the fixed request line, half-closes the stream and receives a bounded JSON
version array. Invalid requests, extra data, missing EOF and expired grants
fail closed. Revocation interrupts socket I/O and prevents unclaimed requests.
An accepted upstream operation cannot be undone. The controller must retain
the revocation handle and signal it when a job is cancelled.

The ordinary child process test checks descriptor handoff using a stub.
The optional TLS tests above exercise the gateway through that same channel.
Package tools still run offline and do not inherit a descriptor from this API.
Giving an arbitrary worker the operator CLI's private JSON grant input would
defeat the boundary. Only the controller may construct that input.

## Explicit public plans

`renovo plan-public < fixtures/public-plan.json` is a read-only **online**
command for a trusted operator on a network-enabled supervisor. The outer
object and permits must be supplied independently of repository content.
Only approve names that may be disclosed to the public registry.
A repository-controlled permit list would make this protection ineffective.
Run untrusted discovery separately with `extract`. The offline `plan`
command remains the default for private or unreviewed snapshots.

Every dependency remaining after the [npm workspace filter](workspaces.md#internal-npm-dependencies)
and policy preflight must match one distinct approved manifest, manager
and registry package. Preflight uses the offline planner through the point
of release selection. It honors manager and path filters, ignored local
names, matching rules and schedules. If a later rule re-enables even one
update kind, the lookup still requires a permit. An exact ignored name
cannot be re-enabled this way. A candidate constraint or minimum group
size can remove all updates after a permitted lookup. Missing required
context or an unsupported current version fails before registry access.

The raw `extract` output still includes internal declarations. For a
default plan, omit permits for recognized internal dependencies. An npm
alias uses the local key for internal matching and the registry target
for permit checks. Enabling `updateInternalDeps` changes the required set.
Review that choice independently of repository content. An unused permit,
a permit for another workspace or an empty list fails before dispatch.
Use offline `plan` if no external lookup is needed.

For Go, approve the exact mixed-case module path and its `go.mod` file
under manager `gomod`. For the `go` datasource,
`example.org/SDK/Client` maps to
`https://proxy.golang.org/example.org/!s!d!k/!client/@v/list`. The original
name remains in the permit, job and lookup key. The supervisor never
contacts the module host, invokes Go, consults GOPROXY or fetches a
module archive. Never approve a private module for this public service.
A plain `go 1.24.0` directive does not add another package. An explicit
`toolchain go1.24.2` yields a separate `golang-version` dependency. Its
permit must name package `go` in the same file. Without that permit the
batch stops before any request. Only the anonymous current download
catalog at `https://go.dev/dl/?mode=json` is eligible. This does not
provide historical patch lines. To intentionally review modules alone, configure
`{"gomod":{"ignoreDeps":["go"]}}` and omit the toolchain permit.
The preflight requires a lowercase dotted domain, at least one path
segment and at most 512 bytes. List entries require a v-prefixed semantic
version. The planner still enforces module path major compatibility.

npm, Bun, Cargo, Bundler and Go modules use fixed HTTPS origins with no credentials, no redirect, and
no operator-supplied URL. Each scope uses one sequential request, even if
a second workspace has the same package. A changed version list between
requests fails the plan. Limits are 32 requests, ten seconds per transfer,
16 MiB of version strings including String descriptors in aggregate and
the ordinary metadata response limit per read. No remote branch can be
created from this invocation. Use an independent policy check for mutable
registries, pagination and authorization before publishing changes.

For npm, the automatic public plan requires matching package names on
the document and each version, plus a version string matching its key.
A nonempty per-version `deprecated` message excludes that version. An
empty string or absent field leaves the version eligible. A non-string
status rejects the entire response. When every release is deprecated,
the candidate list is empty. This filtering applies only to `plan-public`.
The manual `lookup` and `releases` commands preserve raw npm version lists.
An offline plan uses the caller's release list and cannot infer missing
deprecation metadata. See the [reduced public fixtures](providers.md#public-metadata-provenance).

## Separate broker and worker processes on Unix

The trusted supervisor creates a fresh unnamed Unix stream socket pair
for every package. Start the broker as `renovo lookup-channel` with one
endpoint as its bidirectional stdout and a dedicated private pipe on
stdin. Only the broker receives the single lookup JSON envelope over
that pipe. Close the pipe after writing. Start `renovo read-channel`
with the opposite endpoint on stdin and a private result pipe on stdout.
Clear both environments, close all unintended inherited descriptors
and discard the supervisor's copies of both socket endpoints. The
[process test](../tests/lookup_matrix.rs) demonstrates the wiring with
a public grant. The authenticated loopback tests use synthetic secrets.

The worker sends a fixed request and half-closes the socket. It receives
only a version list. It never submits a token name, URL or header.
The worker CLI does not run a package manager. A failed authorization,
expired grant, malformed request or delivery failure must discard the
entire result. Require both child statuses to succeed. Terminate both
children on cancellation, enforce a supervisor deadline and never
reuse either endpoint. The supervisor must authenticate both the grant
and process identity. A socket pair cannot supply filesystem, network,
kernel or account isolation on its own.

Run `cargo nextest run --locked --test channel_cli` on Unix to exercise the
[offline process tests](../tests/channel_cli.rs). They launch the real CLI
with empty environments and synthetic bearer values. Swapping valid npm
and Bundler jobs across grants is rejected, as are individual repository,
workspace and package mismatches. A test relay holds back the last request
byte to observe expiry or cancellation before a registry read. The broker
returns no payload and both processes fail with fixed diagnostics. A
separate pair of readers checks that closing one private channel leaves
the other able to receive its own synthetic response.

These checks assume the controller binds the correct process to each
socket. A worker holding another job's descriptor could use that capability.
The relay tests stop before HTTPS. See the loopback TLS tests above for
requests already in flight. Closing a channel cannot revoke a credential
with an upstream registry.

### Supervised lookup

A trusted launcher can call `renovo lookup-paired` with a private pipe carrying
one bounded lookup envelope. The supervisor uses its installed executable,
a fresh broker process, a fresh reader process and anonymous Unix sockets.
The reader sees the request capability for one package. Only the supervisor
and broker see the original credential. The reader returns compact JSON so
whitespace expansion cannot exceed the broker's response budget. Any child
failure discards the result. The 30-second supervision budget starts after
stdin is read. The launcher must bound its own input producer and close all
unrelated descriptors on exec.

On Linux the `lookup`, `lookup-paired` and `lookup-channel` commands check
before reading a grant, `read-channel` checks before sending the worker's
request and `private-artifacts` checks before reading the control line.
The paired supervisor repeats the descriptor check before spawning. All require
readable `/proc/self/fdinfo`, at most 256 entries including the enumeration
descriptor, and close-on-exec on every descriptor above stderr. Only the
numeric descriptor and a bounded prefix containing its flags are examined.
No target names or contents are requested. A launcher that retains an
inheritable service socket, file or jobserver pipe must close it in the
child before exec. Run these dedicated entry points single-threaded.
The check is a point-in-time preflight, so it cannot prevent a concurrent
thread from changing descriptors. It does not validate the origin of
standard streams. The public planner and public-only broker accept ordinary
caller environments. Before starting either public child the supervisor
applies the same descriptor check as the reader. Close unrelated inheritable
files before a live lookup. The reference job uses
[`public_plan_probe.py`](../scripts/public_plan_probe.py) to supply an
empty environment, close nonstandard descriptors and capture the result
before exposing a successful plan to the workflow.
On other Unix systems the launcher enforces the descriptor policy.

The four metadata commands and all three `private-artifacts` modes also
reject ambient credential settings before reading control data. Name
matching ignores ASCII case, including lowercase npm settings.

- Node and Yarn reject `NPM_TOKEN`, `NPM_AUTH_TOKEN`, `NODE_AUTH_TOKEN`,
  `YARN_NPM_AUTH_TOKEN` and `YARN_NPM_AUTH_IDENT`. Under `NPM_CONFIG_`,
  the final key after an optional registry prefix cannot be `_auth`,
  `_authToken`, `_auth_token`, `auth_token`, `_password`, `keyfile`,
  `userconfig` or `globalconfig`.
- Ruby rejects `GEM_HOST_API_KEY`, `RUBYGEMS_API_KEY`, `BUNDLE_LOCALHOST`
  and `BUNDLE_` keys containing a double underscore, including Bundler's
  encoded registry hosts such as `BUNDLE_GEMS__EXAMPLE__INVALID`.
- Cargo rejects `CARGO_REGISTRY_TOKEN` and `CARGO_REGISTRIES_*_TOKEN`.
- Composer and NuGet reject `COMPOSER_AUTH`, `NUGET_AUTH_TOKEN` and
  `NuGetPackageSourceCredentials_*`. The source suffix is opaque.
- Container and SCM credentials include `DOCKER_AUTH_CONFIG`,
  `DOCKER_CONFIG`, `REGISTRY_AUTH_FILE`, `GH_TOKEN`, `GITHUB_TOKEN`,
  `GH_ENTERPRISE_TOKEN`, `GITHUB_ENTERPRISE_TOKEN`, `GITLAB_TOKEN`,
  `RENOVATE_TOKEN` and `RENOVATE_HOST_RULES`. Host rules may carry
  credentials for multiple registries.

Even empty or non-UTF-8 values fail. The check clears its environment
snapshot. A trusted launcher must still start the supervisor with a clean
environment, since the original values remain in the process and custom
credential names cannot be inferred. The private rehearsal also checks
that the synthetic curl and Podman processes inherit no descriptors above
stderr. It never inspects descriptor targets.

The ordinary nextest suite runs the descriptor regression in fresh
processes with explicit inheritance, independent of build runner handles.
For each metadata command it holds the peer sockets open without sending
input and expects a fixed denial and no bytes on either socket for an
extra descriptor, an injected credential or an empty credential variable.
On a Linux runner with Python 3 use
`cargo nextest run --locked -E 'test(private_preflight_excludes_ambient_fds_only)'`.
For the complete synthetic TLS replay, run
`python3 -I scripts/paired_tls.py target/debug/renovo` on the dedicated
loopback test host described by the script. The launcher closes ambient
CI descriptors before starting the broker.

This command runs trusted Renovo code. Separate processes under one OS identity
do not enforce worker filesystem or network policy. Keep package managers in
separate offline containers and apply independent network policy to the broker.
Stopping either child cannot recall an upstream request already sent.

The paired broker reads an internal grant frame on its private stdin
socket. One NUL byte and a big-endian 32-bit length precede 1–65,536
JSON bytes. The supervisor keeps its end open after sending the frame.
The broker rejects trailing data, EOF and read errors while admitting or
transferring a request. Standalone EOF-delimited JSON grants continue
to work without this lifetime signal. The public-only broker rejects
bearers in both modes.

While reading HTTP metadata, the broker polls the grant socket, its
deadline and the curl child through nonblocking I/O. Idle polls sleep for
five milliseconds. Cancellation or loss of the supervisor closes the
socket. The broker then kills and reaps its own curl child. The supervisor
allows up to one second for cooperative broker exit before forcing a stop.
Scheduling, process creation and kernel reaping have no hard latency bound.
Killing or wedging the broker itself can still leave curl running until
its transfer timeout. Deployments requiring stronger guarantees need a
separately enforced process lifetime boundary.

On Linux, run `cargo test --locked --test paired -- --ignored` with system
curl and loopback networking. During a held TLS handshake the test closes
the grant writer, sends an invalid trailing byte to the public broker while
keeping its grant open, or terminates a disposable supervisor. Each case
requires a disconnect before curl's five-second connection timeout and no
output to the worker or caller. The test checks socket closure and direct
child exit. It neither enumerates descendants nor alters TLS trust.

On Unix the `plan-public` CLI validates every permit before spawning the
first pair. Each approved file and dependency gets its own reader and a
public-only broker. The broker rejects authenticated envelopes and applies
the existing public npm release filter. The supervisor supplies the planner
key from the validated dependency. Neither child receives a repository
snapshot. Inconsistent releases for the same package stop the entire plan.
The direct Rust collection API remains available to callers that supply
their own process boundary.

For an opt-in TLS replay run `python3 -I scripts/paired_tls.py target/debug/renovo`
on a Linux machine meeting the script's prerequisites. The loopback registry
checks exact request counts and synthetic authorization values. Six
concurrent npm, Dockerfile, Bundler, Bun, NuGet and PEP 621 jobs use the same repository, workspace
and package name. Each endpoint requires its own random marker and returns
a distinct registry response. All 30 cross-manager replays must fail before
HTTP, including both directions between npm and Bun on the npm datasource.
Six additional authenticated requests wait for the supervisor's
grant socket to close. Each must disconnect within three seconds and return
no worker payload. Temporary trust is visible only in the test mount
namespace. This uses the host loopback network and does not measure egress
policy.

The Distribution checks use a qualified Docker image and the exact TLS
host, port and repository path. One complete page succeeds. The broker
rejects linked and partial pages, an unexpected range, incorrect repository
identity, duplicate lengths, a truncated transfer, a 403 and two bearer
challenges (on 401 and 200). The challenge realm and next link point back
to the fixture. No follow-up request is allowed. Four more invocations
change the declared host, port, repository path or caller and must cause
zero reads. The test exercises only pre-authorized metadata requests.
Token exchange, package downloads and installation remain outside its scope.

All six private endpoints each serve valid package data with a 401
and a 403. Both statuses must prevent worker output. Changing the caller's
package or providing an empty bearer must fail before transport.

Use `--private-only` to run the six-manager matrix by itself. A local
replay with debug build `00dc5db9ab0b` passed 66 invocations with 24
authenticated requests. These included six normal replies, 12 HTTP
denials and six in-flight cancellations. The remaining 42 cases had
no transport activity. The temporary registry checks the exact bearer
for each path and counts every request.

An earlier three-manager debug replay passed 47 invocations with 31 HTTP
requests, including the explicit denials and cancellations. The earlier
39-invocation run made 27 requests before adding the npm and Bundler
failure cases. The harness counts process launches and compares every
observed request against the expected path and authorization value.

An earlier Linux replay ran six suites, two at a time on one logical CPU.
All 150 invocations passed, including 36 cross-manager denials and 18
in-flight cancellations. This measures fixture reliability under contention.

To exercise public planning locally run
`python3 -I scripts/public_plan_tls.py target/debug/renovo`. Inside a
disposable mount namespace the fixture adapter validates the exact anonymous
curl operation and forwards it to a loopback TLS registry. Two manifests
share one registry name. The harness requires one read for an external
sibling when a direct dependency or alias key is local, and two reads
when only the alias target is local or internal updates are enabled.
A stale permit, a permit for the wrong owner or alias key, or a missing
opt-in permit must result in zero reads. Policy cases count reads for
ignored, disabled, scheduled and selectively re-enabled aliases. They also
cover missing clock data, empty grants and a below-minimum group.
Successful plans retain the full inventory and check only the affected files. The fixture does not test
resolution or TLS identity of the public registry.

## Lazy per-job credentials

The trusted controller can call `isolation::scoped::preflight` with one
validated job and administrator bindings. Each binding pairs an opaque
secret-store handle with an exact repository, workspace, manager, datasource,
package, endpoint and monotonic deadline. Keep the handle and all grant
data in the broker. A repository rule never chooses a credential or endpoint.

Preflight compares every route to the job and rejects extra, duplicate
or missing bindings before resolving any handles. Repeated references to
one package within one job require one binding. Never preflight a combined
set of npm and Bundler permissions. Consume each approved read with
`Approved::issue` and a resolver returning a zeroizing bearer buffer.
Scope and expiry are checked again before resolution and expiry is checked
after resolution. An error must discard the group. The lease cannot be
renewed by slow credential retrieval.

Use `isolation::channel::bind` for delivery. The worker receives only its
endpoint of the unnamed socket. A caller using the older eager API must
already have protected the secret before the gateway sees it. The lazy
interface does not authenticate the administrator or deploy a secret store.

## Offline paired process probe

Use an ephemeral Linux x86-64 CI account with rootless Podman, delegated
cgroup v2, Rust and mold. Build the release CLI first. The image script
uses `ldd` on that executable and its own fixture. Supply only a trusted
build. Keep this scratch image local to the test.

```sh
RENOVO_PAIRED_IMAGE=$(bash scripts/paired_oci.sh target/release/renovo)
export RENOVO_PAIRED_IMAGE
cargo test --locked --test paired_oci -- --ignored
python3 -IB scripts/paired_split.py
```

The production sandbox runs a fixed PID 1 probe as an unprivileged user
with networking disabled. Both the probe and a test-only transport adapter
check for a single loopback interface and no non-loopback IPv4 or IPv6
routes. A mismatched workspace must fail before invoking the adapter.
For the admitted job it checks that the real supervisor retains a synthetic
environment marker while the broker, reader and transport have empty
environments. The adapter accepts a synthetic authorization header only on
stdin and returns metadata containing that marker in a discarded field.
The supervisor must emit just the normalized version. The production
sandbox keeps stdout and stderr private.

This checks the three processes **inside one container**. It does not
separate them into different OS users or test TLS. The adapter replaces
curl inside this image and never opens a network connection. The separate
TLS replay above exercises the genuine transport.

The second probe runs npm and Bundler in sequence. Each job starts two
concurrent containers from the same local image with networking disabled,
a private temporary filesystem and 256 MiB per container (512 MiB per
pair, excluding the host and runtime). The relay checks for a rootless
cgroup v2 runtime before launching either role. The single-container
probe and both split roles read their own kernel ceilings for memory
(at most 256 MiB), tasks (at most 64) and CPU (at most one period of
quota) before starting the channels. They require zero swap allowance.
If the kernel omits `memory.swap.max`, one `SwapTotal: 0 kB` record in
`/proc/meminfo` is required and the host must keep swap disabled. A
permission failure cannot trigger this fallback.

Before reporting success or releasing a final response, PID 1 waits for
the channel children and checks the private cgroup. No other visible
process may remain. The kernel must report zero memory OOM events, OOM
kills, group OOM kills when available and task-limit denials. The
image build runs these checks against synthetic kernel records before
either real container profile launches.

For each of the network, PID and mount namespaces, both containers must
report different inodes from one another and from the launcher. If the
launcher cannot read its own namespace inodes the relay stops before
forwarding the fixed request from
`read-channel` to `lookup-channel`. Only the broker creates the synthetic
bearer and checks its use in the transport. The reader requires the exact
release array and checks that neither the broker marker nor its request
record is visible. A failed launch or namespace check stops the run.
There is no host-network fallback. Run `python3 -IB scripts/test_paired_split.py`
for offline relay failure and cleanup tests with stand-in processes.

CI first uses the real CLI on both sides with a fixture transport.
It then keeps the same reader image and builds a separate broker image
from trusted Linux x86-64 Ubuntu binaries to exercise system curl.
To reproduce the second pass locally, use OpenSSL 3, curl with the
Debian CA bundle location and active loopback in the offline namespace.

```sh
RENOVO_TLS_IMAGE=$(bash scripts/paired_oci.sh target/release/renovo --tls-broker)
export RENOVO_TLS_IMAGE
python3 -IB scripts/paired_split.py --tls-broker
```

Both images still run with `--network=none` and no capabilities. PID 1
in each TLS broker creates a disposable certificate in its own tmpfs.
Only the broker image links its system CA file to this ephemeral root.
The local TLS server listens on numeric IPv4 loopback, accepts a single
connection and checks the exact method, manager path, Host and one
synthetic bearer before responding. It removes the private key file
before the broker starts. Missing loopback or a failed TLS handshake
fails the rehearsal. Do not change the network policy to retry.

These tests leave the worker's default egress denial in place. No
production destination policy or credential authority is installed.
The broker fixture and server share loopback in one network namespace.
A separate supervised broker with destination-restricted HTTPS to a
real registry and a production secret store still needs deployment
evidence and approval.

For a grouped update, pass the complete result of `isolation::jobs` to
`scoped::preflight_jobs` with the approved bindings in any order. The
outer result follows job order. Every inner list belongs to one manager
and one workspace. The same package name in two workspaces requires two
bindings. Missing authorization for the last job prevents the controller
from obtaining any approved read, including for the first job.

## Pinned local grant source on Linux

Use `isolation::scoped::local::Source` in a trusted supervisor when a local
administrator distributes per-job grants. The trust anchor is the expected
32-byte SHA-256 digest delivered independently through an authenticated
control plane. Never compute the expected pin from the file being admitted,
accept it from a repository, or let a worker choose either input. A digest
by itself establishes no administrator identity.

1. Open the approved regular file for reading in a private operator-managed
   directory outside the repository and all worker mounts. Call
   `Source::load(file, expected_sha256, state_directory)`. The service
   account must own the grant file,
   mode 0400 or 0600, with one hard link and a size of 1–262144 bytes.
   The loader reads from offset zero, checks metadata on the descriptor and
   authenticates the exact bytes including whitespace. It requires procfs.
2. Obtain the repository identity and full nonzero lower-case Git object ID from
   the trusted snapshot and build the complete job list with
   `isolation::jobs`. Call `source.preflight(repository, revision, &jobs)`.
   Each source permits a single attempt. No lookup runs during preflight.
   An all-zero 40- or 64-digit Git sentinel cannot identify a revision,
   even when the grant and control agree. The same check applies during
   dispatch and offline scope inspection.
3. Consume each approved route through `Approved::issue` with a broker-only
   resolver. Opaque handles must identify independently authorized secrets.
   Bind the gateway to the corresponding job's private channel. Discard
   the whole group if any step fails.

The following metadata-only schema 1 example uses synthetic, expired
timestamps and no credentials. Dispatch requires a separate schema 2
approval as described below.

```json
{
  "schema": 1,
  "repository": "owner/repo",
  "revision": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "issued_at": 1000,
  "expires_at": 1060,
  "routes": [
    {
      "workspace": "web",
      "manager": "npm",
      "datasource": "npm",
      "package": "demo",
      "endpoint": "https://registry.example.invalid/demo",
      "handle": "npm-1"
    }
  ]
}
```

The input uses literal JSON strings with no escape sequences. Handles
are unique per route and contain 1–64 ASCII letters, digits, underscores
or hyphens. Unknown fields are rejected. Times are UTC Unix seconds,
with a maximum validity interval of 60 seconds. The supervisor converts
the remaining interval at load time to a monotonic deadline. Loading
and validation consume lease time. Protect the host clock and rotate
the trusted pin for each batch. The source does not install a secret store,
authenticate a worker process or enforce network destination rules.

### Cross-process replay prevention

Provision one persistent service-owned mode 0700 state directory for all
supervisors accepting the same approvals. Keep it separate from launch
ledgers, repository files, worker mounts and caches. Its parent directories
must be trusted. Use a local filesystem with atomic exclusive creation and
durable file and directory synchronization. No supervisor may substitute a
fresh directory on restart. Missing directories, final symlinks, unexpected
owners, permissions or changed directory identities reject the load.

After verifying the pin, the loader opens the state directory by descriptor.
It exclusively creates an empty mode 0600 marker named `used-` followed by
the lowercase hexadecimal SHA-256 digest. It synchronizes the marker and
directory, then verifies the entry still names the original empty file
with one link and private permissions. A concurrent or later attempt using the same
bytes fails. The marker is retained even if parsing, preflight, resolution
or delivery fails. A retry requires a fresh administrator approval with a
different pin. A crash can consume an approval without completing the job.
The loader never overwrites or deletes state.

The guarantee covers identical pinned bytes in one shared state directory.
Separate hosts with independent disks need a shared authority enforcing
single use. Restoring old state, replacing the directory or allowing another
writer under the service account can invalidate the guarantee. The operator
must manage retention and storage capacity. Retain markers until the control
plane has irrevocably retired their pins.

Run `cargo test --locked --lib isolation::scoped::local::` on Linux for
synthetic pin, ownership, file mode, single-use, expiry and mixed-job checks.
Two child processes open the same grant before the test releases their
start gates. Exactly one can preflight the group. Both exit before a third
process tries the same pin and must be denied. Only temporary test state
is used. No network access or actual credentials are required.

### Broker-side collection with a private credential directory

For a Linux supervisor, use `Source::collect` instead of calling
`preflight` manually. It consumes the admitted source, partitions the
supplied group, validates **all** grants and resolves one handle at a time.
Only the broker supplies the Authorization header. Every read uses the
pinned route, system TLS trust and the existing one-shot HTTPS gateway.
The broker returns separate version lists per manager, workspace, data
source and package. Keep the entire result in the trusted supervisor.
Do not send this aggregate, the directory descriptor or grant material
to a worker. Give each job only its own normalized metadata.

The controller supplies the authenticated digest, trusted policy file,
persistent replay state, private token directory and verified snapshot
identity. An embedding example follows.

```rust
use renovo::{
    Group,
    isolation::{Denied, scoped::local::{JobMetadata, PrivateFiles, Source}},
    sandbox::Cancellation,
};
use std::{fs::File, path::Path};

struct BrokerConfig<'a> {
    policy: File,
    expected_digest: [u8; 32],
    state: &'a Path,
    secrets: &'a Path,
}

fn read_group(
    config: BrokerConfig<'_>,
    repository: &str,
    revision: &str,
    approved_group: &Group,
    cancellation: &Cancellation,
) -> Result<Vec<JobMetadata>, Denied> {
    let source = Source::load(config.policy, config.expected_digest, config.state)?;
    let mut store = PrivateFiles::open(config.secrets)?;
    source.collect(repository, revision, approved_group, &mut store, cancellation)
}
```

Use a dedicated service-owned mode 0700 credential directory with trusted
ancestors, separate from replay state and launch ledgers. The supervisor
pins the directory by descriptor and never enumerates the entries. It
checks the named directory against the descriptor before and after each
read. Replacing the entire directory requires opening a fresh store. Each
handle names one regular file owned by the service account with mode 0400
or 0600, one hard link and 1–4096 bytes of raw bearer text without a
trailing newline. Use immutable files and atomic replacement for rotation.
Bearer text needs at least one alphanumeric character or one of
`-._~+/`, followed by more of those characters and optional trailing
`=` padding. Embedded padding and padding alone are invalid.
The broker rejects a bearer appearing literally in its route, including
the approved URL passed to curl. The file store also checks the opaque
handle. Offline scope inspection applies these checks without opening a
network connection. Never encode a token in a route or handle.
The broker compares the file identity, access mode, owner, link count,
size and change and modification timestamps on the open descriptor
and directory entry. A change observed while reading denies that request.
Rotation after the last check cannot revoke an already admitted token.
Do not provision secrets in the checkout or image. The service account
and its filesystem must be trusted. Each route needs a distinct handle.
The administrator remains responsible for assigning the correct token
and endpoint. Handle uniqueness alone cannot verify token privileges.

### Bind a credential file to an approved route

Use control schema 2 for new private artifact jobs. This selects bound
files for every lookup. Library callers can use `PrivateFiles::open_scoped`.
Provision every file in that directory with
a UTF-8 JSON header ending in LF, at most 4096 bytes including LF, followed
immediately by the 1–4096 raw bearer bytes without a trailing newline.
The file permissions and rotation rules above apply. This example shows
only the header, without the private bytes.

```json
{"schema":1,"handle":"npm-1","repository":"example/repo","workspace":"web","manager":"npm","datasource":"npm","package":"demo","endpoint":"https://registry.example.invalid/demo"}
```

The broker matches the filename and every header field against the approved
route before returning the token for that request. It never substitutes
an unscoped credential. Unknown fields, duplicate keys, escaped string
values and missing scope fail. The batch policy still binds the revision,
request bytes and expiry. A credential file can be reused for that same
route under a new authenticated approval. The operator must independently
provision each binding and use a least-privilege token for it. This check
cannot detect incorrect labeling or excessive permissions at the registry.
Files are checked on demand, so a later mismatch can follow successful
earlier metadata reads. It prevents worker dispatch for the whole batch.

Open a new scoped file store per approved batch. For the store's lifetime
it remembers up to 4,096 private SHA-256 fingerprints, each bound to the
first approved manager and canonical HTTPS origin (including a nondefault
port). It never emits these fingerprints. Reuse by another manager or at
another origin fails before the second request, even with independently
valid scope headers. For example, one GitHub Actions job must use separate
tokens for tags on `api.github.com` and images on `ghcr.io`. The same
manager can reuse a token on the same origin across separately approved
package and workspace bindings. A shared origin can still host multiple
tenants, so operators must check each exact path and permission separately.

For a shared mirror that requires distinct workspace credentials, set
`isolate_workspace_tokens` to `true` in a trusted schema 2 control or
open the store with `PrivateFiles::open_workspace_scoped`. Each bearer
is then also bound to the exact first workspace. A child directory
counts as another workspace. A separately approved package in the same
workspace can still use that token at the same origin. Omit this field
to retain manager and origin separation without workspace separation.

These checks apply to offline scope inspection and dispatch. They cannot
detect shared secrets in separate stores or batches. Legacy unbound
files and external stores retain their own credential separation policy.

External providers can override `SecretStore::resolve_for` to check the
approved grant as well. The default forwards the handle and original
expiry to `resolve`. A scoped file store rejects handle-only resolution.

Alternatively implement `SecretStore::resolve` using a trusted external
service. Enforce its deadline, return a zeroizing buffer and avoid logging
handles, credentials or responses. The supervisor limits groups to 4,096
updates and applies a cumulative 16 MiB allowance to returned version text
and string descriptors. On failure, expiry or observed cancellation the
entire return value is discarded. Already issued registry reads cannot
be recalled. A blocking credential provider or HTTPS operation can delay
cancellation until it returns. This API is a trusted broker component.
Process identities, network policy and worker isolation remain separate
deployment responsibilities.

The following synthetic test uses two distinct local bearer files with
the same package name and workspace. The server requires different
headers on the two routes and supplies different versions. A substituted
handle mapping fails the original pin before any lookup. The final check
requires exactly the normalized npm and Bundler results.

```sh
cargo test --locked --lib loopback_metadata_auth_and_redirect_denial_pinned_supervisor -- --ignored
```

### Authenticate the batch and runtime inventory

A dispatch grant uses the same repository, revision, time window and
routes as the metadata-only example, with `schema` set to **2** and one
additional required field, `batch_sha256`. The administrator must review
and freeze the exact artifact request first. Check all local image IDs
against an independent inventory of trusted images, check resource limits
and verify that the group and original files belong to the stated revision.

1. Have the trusted approval service compute the lowercase hexadecimal
   SHA-256 digest of the approved artifact request. This includes the
   entire schema 1 dispatch object, including every manager policy,
   worker count, capacity, target, manifest, prior lock and whitespace.
2. Put that digest in `batch_sha256` in the separate schema 2 grant file.
   Authenticate the complete grant file using its own independently
   distributed `policy_sha256`. Keep approval creation outside the runner.
   Never derive the expected digest from the untrusted incoming batch.
3. Dispatch those exact bytes. For the CLI, hash only the bytes after
   the control line's first LF through EOF. A final newline is significant.
   Even reformatting a reviewed request requires a new approval.

The supervisor compares the frozen grant digest to the actual dispatch
bytes before resolving any credential. It rejects metadata-only grants
during dispatch and rejects dispatch grants in standalone metadata calls.
A changed image, larger budget, different target or modified manifest
cannot reuse the approved grant. The pin commits to the supplied image
IDs. It does not verify their origin or establish that they are installed.
The controller must still protect private paths and the grant trust anchor.

### Check targets before launching offline jobs

On Linux, call `source.tracked_artifacts(repository, revision, input, &mut
store, &ledger)` to join the private metadata supervisor and the offline
dispatcher. Pass the same trusted request bytes as `tracked-artifacts`,
bounded to 16 MiB, and a newly opened launch ledger. Keep its directory
separate from persistent grant state. The library consumes the same parsed
group throughout. Structural batch checks, selected runtime policies and
queue admission run before credential resolution. Metadata is collected
once per manager, workspace, data source and package. Every requested
target must match a returned release in its own scope. This path accepts
exact semantic versions, with an optional leading equals sign for Cargo.
A range or unavailable target rejects the group before the first launch.

After the byte pin and route checks, the supervisor reconstructs every
manifest edit before the first credential lookup. It checks the worker
input size and NUL constraints, including any previous lock. A stale npm
declaration therefore also prevents an earlier Bundler lookup. Only one
tentative edit is retained at a time. Each launch repeats the edit from
the same immutable snapshot. This trades an extra edit pass for avoiding
both unnecessary credential use and a queue of prebuilt worker frames.
The preflight does not parse the prior lock or run a package manager.

After each worker returns, the supervisor matches every changed direct
installation against that same requested release, including build metadata.
For example, an npm edit to `^1.1.0` with an admitted target of `1.1.0`
must not return a cached `1.2.0`. Any mismatch discards the whole batch.
This does not authorize transitive dependencies or verify archive bytes.

For artifact admission the supervisor indexes the exact requested targets
once, then checks and drops each page before resolving the next credential.
All versions still count against the cumulative metadata budget. A missing
target stops later reads immediately. The standalone inspection API
continues to return complete job metadata. A local TLS control leaves the
npm credential absent and withholds the earlier Bundler target. The broker
must report the missing target before it tries to open the npm credential,
with zero launches and no artifact output.

Each fresh
networkless container receives its own edited manifest and optional
previous lock. The private store, grant files and complete group stay in
the supervisor. The credential lease covers the metadata operation. The
offline jobs have independent runtime limits and need no credentials.
The caller must authenticate the repository snapshot and operator policy,
then verify generated artifacts and archive provenance independently.
Use `private-artifacts` to enforce this gate. The separate
`tracked-artifacts` command records offline launches without consulting
private registries.

The synthetic loopback test with an unavailable npm update uses no worker
runtime. It requires both authenticated reads to complete, a target
mismatch and an empty launch ledger. Run the provisioned test separately
after the [offline image setup](sandbox.md#offline-cargo-and-bundler-image-probes)
with `RENOVO_NPM_IMAGE`, `RENOVO_BUNDLER_IMAGE` and `RENOVO_RAKE_VERSION`
set. It uses the same manifest directory for both managers, verifies two
distinct launch records and the two expected lockfiles, and waits for
automatic removal. It does not publish either artifact.

```sh
cargo test --locked --lib loopback_metadata_auth_and_redirect_denial_stops_unlisted_target_before_dispatch -- --ignored
cargo test --locked --lib pinned_registry_then_offline_workers -- --ignored --test-threads=1
```

### Private artifact command on Linux

After a restart, preserve the launch ledger and private output directory.
A previous launch, incomplete temporary output or completed result prevents
admission before the new approval is claimed. Check the old ledger with
`sandbox-status` and reconcile any survivors independently. Keep the original
replay state, supply fresh empty launch and output directories, and obtain a
new approval if the earlier pin was consumed. The supervisor never resumes
a partial result or deletes a previous record.

Run `renovo private-artifacts` without positional arguments under a
dedicated service identity. Feed it from a trusted controller over a
private stdin pipe. Never accept either input record directly from a
checkout or worker. Do not include tokens in this stream, in arguments or
in the environment. The command resolves credentials through
`PrivateFiles` only. It uses the system TLS trust store.

The first record is one compact UTF-8 JSON object followed by LF, at most
64 KiB including LF. Use the following fields. Paths must be absolute,
canonical and literal JSON strings. All five directories must be distinct,
non-nested, mode 0700 and owned by the service, with trusted ancestors.
The directory containing the policy counts as the first of the five.

| Field | Value |
| --- | --- |
| `schema` | Integer 2 for new jobs. Integer 1 remains readable for migration. |
| `repository` | Verified repository identity from the operator |
| `revision` | Verified full lowercase Git object ID |
| `policy_sha256` | Independently authenticated 64-character lowercase hex pin |
| `policy` | Absolute path to the private schema 2 dispatch grant |
| `secrets` | Private token directory |
| `scoped_credentials` | Omit for schema 2. Only an explicit `true` is also permitted. |
| `isolate_workspace_tokens` | Optional `true` for schema 2 only. Rejects cross-workspace bearer reuse. |
| `state` | Persistent replay state shared across invocations |
| `launches` | Empty directory reserved for this batch's launch ledger |
| `output` | Empty directory reserved for this batch's result |

The control version and approval version are independent. The trusted
controller chooses the file format. The separately authenticated approval
still uses policy schema 2 for execution or policy schema 3 for local
inspection. The artifact request remains schema 1.

| Control schema | `scoped_credentials` | Dispatch | Scope inspection |
| --- | --- | --- | --- |
| 2 | Omitted or `true` | Bound files | Bound files |
| 2 | `false` | Reject | Reject |
| 1 | `true` | Bound files | Bound files |
| 1 | Omitted or `false` | Legacy raw files | Reject |

The control, pinned policy, each route and each binding header must be
JSON objects. Positional arrays are rejected even with the expected values.
An invalid control fails before a pin is consumed. A malformed policy,
route or binding encountered after claiming a pin leaves it consumed.
Both control versions reject null or non-boolean scope flags and duplicate
fields. Schema 1 rejects `isolate_workspace_tokens`. Schema 2 rejects
an explicit `false` for this field. Bound mode never retries a credential
as a raw bearer. Do not let the repository choose the control schema.
An operator retaining schema 1 must explicitly enable scoped credentials
to enforce file bindings.

The remaining stdin bytes are the complete schema 1
[artifact request](sandbox.md#batch-supervisor), limited to 16 MiB. Close
the pipe after the JSON document. The body must match the administrator's
[`batch_sha256` approval](#authenticate-the-batch-and-runtime-inventory). The CLI does
not open a checkout or authenticate the process writing the pipe.

On success, read `artifacts.json` inside the output directory. It contains
the proposed path-to-lockfile map, written with mode 0600 via a synced
temporary file and a no-overwrite operation. The supervisor rechecks the
locked directory's identity, permissions and emptiness after dispatch.
Before reporting success it verifies that the same private directory
still names the published file with a single link and mode 0600. Keep
the parent path under exclusive operator control. Treat the file as private
untrusted output. The only stdout fields are `schema` (1), `files` (count)
and `bytes` (sum of UTF-8 content lengths). A failed batch returns nonzero
and a fixed diagnostic. Never consume output after a nonzero exit, even
if a crash or synchronization error left a file. Retry with fresh launch
and output directories, a new approval and the **same** replay state.

Run `cargo test --locked --test private_artifacts` for subprocess tests of
redaction, input framing, directory separation and replay. The provisioned
`pinned_registry_then_offline_workers` test above exercises this command's
handler with a test-only loopback trust anchor, both worker images and
the private output file.

### Offline migration check for scoped credentials

When migrating from raw files, provision a separate private directory
of bound credentials. During mixed-version operation use control schema 1
with `scoped_credentials` explicitly set to `true` on both builds. Once all
supervisors support control schema 2, select it and omit the flag. Rollback
to an older supervisor requires the explicit schema 1 bound setting.
Keep the same replay state across upgrades and rollbacks.

Run `renovo private-artifacts --check-scopes` with that control record and
the exact intended batch bytes. Supply a separate independently approved
**schema 3** policy. Its
fields match the schema 2 dispatch policy, including `batch_sha256`, but
it authorizes local inspection only. Dispatch rejects schema 3 and this
check rejects schema 2. Use distinct approval pins and retain the same
durable replay state. Loading a pinned policy consumes it even if a later
check fails. Do not try a live approval as a diagnostic.

The command checks directory ownership, empty output and launch directories,
the batch hash, scheduler admission, target syntax, complete route coverage
and the same local worker input checks as dispatch.
It opens each bound file in turn, validates its header and token format, then
drops the credential. It makes no registry call, runs no workers and writes
no artifacts or launch records. The replay marker is the only persistent
change. For two approved routes success returns
`{"schema":1,"offline":true,"scopes_checked":2}`. Failure returns no
partial count. This does not establish registry token privileges, available
versions, image readiness or subsequent file contents. Obtain a fresh
schema 2 approval for the actual run.

For example, a trusted operator can feed an already assembled, private
two-record stream to the reviewed executable. Keep the control record,
batch, approval files and credential directory outside the checkout.

```sh
"$BUILD" private-artifacts --check-scopes < "$INSPECTION_INPUT"
```

If inspection rejects a stale binding, compare its route with the
independently approved policy. Restore the correct file from the trusted
credential source. Keep all consumed markers and obtain a new schema 3
approval before inspecting again. Replacing the token or copying the
same approval to another filename cannot renew the pin. An unbound raw
bearer file is valid only for schema 1 dispatch with `scoped_credentials`
omitted or false. Inspection requires bound files for every route and
never falls back to raw credentials. Keep the strict setting enabled
for the subsequent dispatch to enforce those bindings at lookup time.

### Aggregate private dispatch metrics

Use `renovo private-artifacts --stats` with the identical private stdin
stream to instrument a real batch. This option runs the batch once.
It uses the normal approval, private output directory and replay claim.
Do not retry the command just to obtain statistics.

Stdout is a schema 1 object with `success`, `stats` and `artifacts`.
The [nine dispatch counters](sandbox.md#measuring-dispatch-reservations)
cover queued and pending jobs and MiB, peak outstanding jobs and reserved
MiB, stalls, accepted jobs and reservations at exit. They stay zero
through preflight and private metadata authorization. A later failure
retains aggregate counters after joining workers. The artifact field
contains the original `schema`, `files`, `bytes` summary on success and
is null on failure. A failed batch still exits nonzero with a fixed
diagnostic. Even a full accepted count cannot authorize a partial or
failed private output.

For an operator dashboard, track failures separately from admission
stalls. A nonzero `reserved_at_exit_mib` warrants investigation. These
counters measure scheduled reservations. Use separate host telemetry for
actual memory pressure, OOM events and simultaneous peak usage. Keep
these aggregate reports on a private monitoring channel. They omit
manager and package names, job identities, paths, refs and image IDs,
but workload sizes and counts can still be sensitive.

### Private command rehearsal

On an unprivileged Linux host with Git, Python 3, Bubblewrap and executable
temporary storage, run the following with a trusted native build.

```sh
python3 -I -B scripts/rehearse_private.py --binary "$BUILD"
```

The driver uses disposable mount, PID and network namespaces.
The first five invocations exercise `lookup --check-route` without
credentials. Both accepted modes, a mismatched workspace and an explicit
null bearer run with a marker that detects any curl or Podman attempt.
The fifth invocation admits the exact Python metadata scope, endpoint
and authorization mode used later in an unsupported worker batch.
The rehearsal checks count-only success records and exact, redacted
failure messages. These invocations do not consume replay claims.

Before issuing the artifact grants it checks 17 synthetic Hub lookups
with the current binary. Eight use accepted aliases across the current
and compatibility endpoints, including the default library namespace.
Five incorrect namespaces, repositories, hostnames or ports must fail
before starting curl. Four incomplete or incompatible pages must fail
after exactly one call. The synthetic tool checks the exact endpoint
and bearer input and records both invocation and successful validation
in the disposable workspace. It never contacts Docker Hub. These cases
are separate from the loopback TLS counts and do not test Hub availability,
DNS, certificate trust or live authentication.

The candidate then runs six `lookup-paired` requests under the same
network isolation. The npm job in `apps/site` targets the `demo` packument.
The Bundler job in `services/api` targets the `rake` versions list. For
each job the synthetic curl must receive exactly one request to the
approved origin, with its own marker supplied on stdin. Only the expected
version may reach the reader. With the job and grant scope still equal,
a swapped registry URL or a sibling package on the correct host must
fail before curl starts. These probes use synthetic markers and local
responses. They do not test the registries' live authentication schemes.

The Podman launcher maps child status 76 to the fixed diagnostic
`npm and Bundler registry routes`. Check both endpoints and the
per-manager response formats if that phase fails. Do not print the
child request, headers, raw output or environment. The driver discards
those details and exits with its own failure status. The TLS canary,
artifact counts and replay claims are independent of these probes.

Six offline artifact probes run before any credential or approval file
exists. A synthetic npm worker preserves a prior locator after changing
the root requirement. The HTTPS mirror must pass and the local tarball
must fail. The Bundler control accepts a registry spec and rejects
substitution with a path, Git or plugin source. Each case requires one
runtime preflight and one complete worker response. An early denial or
partial output fails the rehearsal. These probes use no replay claims.

Four more offline batches pair an npm job in `apps/site` with a Bundler
job in `services/api`. Each synthetic Podman invocation must have a
distinct container name, the exact private tmpfs and resource options,
and only its own edited manifest and prior lock in stdin. Both launch
scripts create `workspace` on their own container's `/tmp`. The first
batch checks both lockfile paths. Two memory reports exercise 128 MiB
and 96 MiB reservations together at 224 MiB and serially at 128 MiB.
A fourth batch supplies a reported maximum one byte above the npm
reservation after the Bundler worker finishes. It must return no samples.
Across these four batches all eight sampled names must differ. This
detects fixed per-manager cleanup names, without asserting global
uniqueness of random names.

Two more batches use the same workspaces with invalid npm policy. One
limits total capacity to 127 MiB, below npm's 128 MiB reservation. The
other substitutes a mutable image tag for the pinned npm digest. The
Bundler job would fit either budget and comes first in the admission
queue. Both batches must fail with all counters zero, no runtime
preflight, no worker marker and no artifact output. Local CLI checks
with synthetic tools observed both denials. The script also rejects
simulated early preflight, partial admission and extra report fields.

These checks exercise the CLI, admission counters and launch contract.
The synthetic measurements do not establish kernel enforcement or actual
mount separation. The independent [OCI checks](sandbox.md) require real
rootless containers.

Bubblewrap must support `--unshare-net` and the host must permit network
namespace creation and loopback setup. A denied setup ends the rehearsal
without retrying on the host network. Both curl and Podman are synthetic adapters and
neither makes network calls. Each metadata process receives only its
expected synthetic header over stdin. Each simulated worker launch
must have the selected image, offline flags and its own edited manifest.
The CLI must return aggregate statistics and persist both locks only
in the private output. A byte mismatch, a mismatched credential workspace
and a pair of valid but unbound legacy bearer files each consume a distinct
approval. The successful case needs a separate grant. A replay uses fresh
output and launch directories with the original replay state. All four
denials must finish before any transport or worker launch. The rehearsal also tests the offline inspection
and verifies that a fresh inspection-only policy cannot start dispatch.

The fixture deliberately puts the synthetic npm binding in the Bundler
slot. It expects a refusal, repairs the file and expects the consumed
policy to fail again. A new inspection pin must verify both routes.
Every attempt must leave an empty, singly linked mode 0600 replay
marker owned by the supervisor. On replay the marker's device, inode
and change time must remain unchanged, including across binary switches.
The `inspection` summary counts two checked scopes, one stale binding
denial, one replay denial and one dispatch denial. The driver also
checks for unexpected tool calls and output or launch records during
inspection. These counts are separate from the simulated dispatch totals.

The candidate uses control schema 2 with the file-format flag omitted.
It also receives eight fresh approvals counted under
`inspection.invalid_input_denials`. Both inspection and dispatch must
reject each of the following inputs.

- A syntactically valid but stale npm declaration.
- A prior lock containing a NUL byte.
- A 257 MiB npm job under a 256 MiB ceiling, even though the Bundler
  job that sorts first fits.
- A third job for a Python `pep621` manifest with its own matching
  synthetic metadata binding, pinned image and enough capacity.
  The artifact dispatcher has no Python worker.

Every policy pins exactly the bytes under test. Once the trusted control
and pinned file have passed validation, the local source consumes the
approval before checking the worker batch. Every denial must leave its
own durable replay marker, zero dispatch counters when requested, and
no launch, tool call or artifact.

For `inspection.busy_ledger_denials` the rehearsal process holds an
exclusive lock on the empty launch directory. Two separate candidate
processes, with and without `--stats`, must reject the valid dispatch
before claiming its policy. Releasing the lock must allow the same
control and batch to succeed once. The regular fixture ends with 15
claims and the upgrade sequence with 18. This protects one ledger only.
Independent launch directories do not share a process-wide budget.
Provision an external service or host limit across CLI processes.

#### Rehearse an upgrade and rollback

Supply two independently reviewed, byte-distinct Linux builds supporting
schema 3 inspection policies. The previous build must accept scoped control
schema 1 and the candidate must accept control schema 2. Both commands
below exercise the same sequence.
Use the first with Bubblewrap or the second with rootless Podman.
Both isolate the synthetic tools from the host network.

```sh
python3 -I -B scripts/rehearse_private.py --binary "$BUILD" --previous "$PREVIOUS_BUILD"
RENOVO_REHEARSAL=podman python3 -I -B scripts/rehearse_private.py \
  --binary "$BUILD" --previous "$PREVIOUS_BUILD"
```

The driver exposes both executables read-only and replaces a temporary
symlink to select the previous build, the candidate, then the previous
build again. All three selections use the same disposable replay state.
Every attempt uses the selected build's control format. The previous build
gets schema 1 with explicit scoped credentials and the candidate gets schema
2 with no flag. Only the control envelope changes on replay. Each build
must reject all earlier switch pins and accept a fresh one. Success
adds `"switch":{"selections":3,"replay_denials":3}` under `inspection`.
The run uses only synthetic credentials. Never supply private grant files
or real tokens to this driver. Use only trusted binaries. This checks replay behavior
across local process changes. It cannot establish signed provenance,
crash durability or a successful service rollout.

The separate ignored tests selected by `pinned_registry_then_offline_workers`
use real loopback TLS and provisioned rootless images. The three-manager
cases place npm, Cargo and Bundler in the same workspace and use two
512 MiB reservations. One case intentionally conflicts with an npm
override after at least one other job has finished. The entire private
result must be withheld and reservations returned on failure. The tests
use a test-only certificate path and synthetic credentials.

A second failure case starts with a real offline npm control. It updates
`^1.0.0` to `^1.1.0` while retaining the prior compatible `1.2.0` node.
The same manifest and lock then go through private dispatch with only
`1.1.0` approved. The npm launch must be recorded, no artifact map may
escape and all memory reservations must return to zero. Both this case
and the successful three-manager case require scoped credential files for
all three lookups. The two-manager fixture retains raw bearer compatibility.

In the successful three-manager case, Cargo receives a prior v4 lock via
the same private stdin bridge. The supervisor independently verifies the
returned Cargo lock against its exact manifest patch and a fixture digest
from the image's directory source. The verifier must reject both a different
approved checksum and npm bytes substituted for the Cargo output, even
though both workers looked up `demo` at the same target version. This
check covers only the Cargo evidence. The npm and Bundler fixtures do not
supply complete publication receipts. No subset of the group is published.

The npm worker reconciles a stale manifest requirement in a v3 lock whose
target node is already present. The supervisor checks the entire returned
graph against the edited manifest, exact npm origin and fixture SHA-512.
It verifies the synthetic compressed bytes independently and rejects an
old archive. No archive is passed to npm, fetched or installed. The stale
starting graph still fails locked publication preflight. A separate control
with the old exact leaf passes that preflight.

After all three worker containers exit, a separate test-only container
reads installed Rake and Bundler metadata from the same preloaded Ruby
image. It has a 256 MiB memory limit, a 60-second timeout, no stdin and
a 1 KiB stdout limit. Only fixed Ruby code runs. The metadata process
receives no credentials, Gemfile or lock bytes. It is a separate inspection
outside the three scheduler reservations and the launch ledger.

The test requires the installed Rake version to equal the approved target,
the installed gem to be platform-independent with no runtime dependencies,
and the generated lock to contain just that RubyGems spec and its exact
direct requirement. The Bundler trailer must identify the installed tool.
The platforms must be unique and name generic Ruby or the local Linux
platform reported by the image, allowing an omitted libc suffix. When a
readable cached Rake archive exists, the probe reads at most 1 MiB plus
one byte, rejects oversize or empty archives and reports their SHA-256.
The test accepts an absent checksum section or one Rake entry. A checksum
must match the cache digest when both are present. Without a local archive
only the checksum syntax is checked. Neither case supplies an independent
publisher receipt. Stale versions and additional dependencies are rejected.

### Networkless CI rehearsal

The reference job selects `RENOVO_REHEARSAL=podman` for both synthetic
CLI drivers. A private root filesystem contains only the tested build or builds,
the Python and Git programs and the synthetic tools. System library
directories are read-only. The outer rootless runtime requests no network,
no proxy forwarding, no capabilities, a read-only root, a bounded tmpfs
and UID 65534. The synthetic inner Podman records requests without
starting containers. It cannot access the host runtime socket. The
real worker integration lives in the separate CI job.

The earlier Bubblewrap invocation exited before the reference suite
and supplied only a generic error on the hosted runner. Its precise
cause remains unconfirmed. The explicit Podman mode uses the runtime
already exercised by worker tests. It never falls back to running the
fixture directly. A failed launch emits a fixed diagnostic category
without child output. Local Bubblewrap remains the default.

### Grant reception and lease timing

The private `lookup-channel` command checks the worker endpoint before
reading the grant. A socket on stdin must be an unnamed supervisor pair
with the zero marker and a length-prefixed frame. A named socket or a
nonzero marker fails immediately to preserve cancellation and the shared
lease deadline. Use a dedicated pipe for standalone JSON.

On an unnamed supervisor socket the broker starts a monotonic clock
before reading the frame marker. The marker, size and payload share one
30-second maximum. Every blocking read gets only the remaining time.
A shorter approved TTL includes time spent receiving the frame. If the
grant arrives too late, the transport callback is never invoked.
The broker parses the zeroizing frame directly. This eliminates the
second 65,537-byte staging buffer and a throwaway response map on this
path. The supervisor still owns cancellation and the outer deadline.
Operators sending standalone JSON through a pipe must bound that pipe's
lifetime separately.

### Worker response deadline

The worker uses a single monotonic deadline for its fixed request,
response chunks, EOF and decoding. A successful partial transfer never
renews the timeout. A worker with no budget sends no bytes. The existing
30-second ceiling and 16 MiB response cap still apply. The clock is
checked before and after parsing. It cannot preempt the parser. The
broker still enforces its own potentially shorter grant lifetime.

The registry client and worker channel cap response buffer growth as well
as logical length. The curl subprocess has three additional bytes for its
HTTP status. Ordinary and paired readers consume at most one excess byte
and reject overflow even after a successful process exit. A full 16 MiB
body followed by a status previously permitted a 32 MiB vector allocation.
The capped writer reserves the status in the final growth step. The broker
also bounds JSON escaping before sending any release names, then drops
the version list before waiting for the worker. These limits apply to wire
buffers. Decoded strings and provider-specific parsing still need memory.

### Request-time resolution for private sockets

When handing a socket to a worker, call `channel::bind_scoped` on one
preflighted package. Keep the controller's revocation handle and invoke
`broker.serve_with(resolve)` on the broker side. The resolver takes just
that binding's opaque handle. For a scoped file store use
`broker.serve_scoped(|handle, grant| store.resolve_for(handle, grant))`
with the `SecretStore` trait in scope. The store sees the trusted route
and its original deadline only after a complete request. A closed socket, extra request bytes,
revocation before admission or expiration before admission costs no
credential lookup. The broker checks revocation again after resolution
and before starting transport. Revocation cannot interrupt a secret store
already handling a request or recall an accepted network request. Apply a
deadline in the secret store as well. The existing `bind` API accepts a
previously issued gateway and therefore acquires credentials earlier.
The direct private batch collector has no worker request socket.

The Linux TLS test ending in `_lazy_scope` preflights two routes per
manager (npm, Dockerfile and Bundler). One child completes its socket
request before the supervisor cancels the grant. That path must not
touch a handle. A separate child gets the approved package's versions
through its own descriptor. The loopback registry checks the distinct
synthetic authorization value per route. The test trust anchor is
injected only in the test build after resolution.

#### Shared registry, different manager credentials

On Linux with system curl, OpenSSL, Python 3 and loopback networking, run
the scoped file and socket regression from the repository root.

```sh
cargo test --locked --lib isolation::tls_tests::loopback_metadata_auth_and_redirect_denial_shared_registry_files -- --ignored --exact
```

The main CI workflow selects this test with the loopback prefix. The
Reference checks coverage run skips ignored tests.

The npm and Bun grants share a repository, workspace, npm datasource,
package and HTTPS endpoint. For each manager the broker first receives
a complete request bound to the other manager's file handle. The file
exists and its header matches its filename. In a store opened with
`PrivateFiles::open_scoped`, the manager mismatch must cause `resolve_for`
to return `Denied::OutsideJob` before transport. The requesting socket
must reach EOF with no bytes.

After the npm read, the test replaces Bun's file atomically with the
correct Bun header and the already-used npm bearer. Resolution must reject
it with `Denied::InvalidCredential` before calling the transport, again
with an empty socket response. The test then restores the distinct Bun
credential. The separate offline inspection test checks that repairing
the file does not restore a consumed approval.

With the correct handle, a Python child sends the fixed request over a
fresh descriptor. The loopback server checks for exactly one synthetic
bearer header per request, first for npm and then for Bun. It includes
both synthetic values in an unrelated metadata field. Each child must
receive exactly `["1.2.3"]`. This checks broker authorization and response
projection. The test runs no package manager and produces no lockfile or
publication receipt.
