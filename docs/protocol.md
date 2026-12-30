# Provider protocol v1

Use `renovo provider` with one JSON request on stdin. End the message with EOF. The envelope carries inclusive minimum and maximum schema numbers plus an unsigned correlation ID. An unsupported range is rejected before dispatch. Each invocation is independent and accepts up to 16 MiB. Start with a capability query.

The envelope, request, successful reply, update and dependency records
require JSON objects with named fields. Positional arrays are invalid,
including operations starting with a tag and dependency records inside
an extraction reply. This applies to both streamed and in-memory
requests. The arrays of dependencies, operations and versions retain
their order. No repository snapshot format changes with this rule.

The request decoder reads typed fields in any order and checks their
exact combination before schema negotiation. An explicit null never
stands in for an omitted field. Tests exercise all 32 combinations of
the five payload fields for each operation with the tag last. Malformed
arrays fail before the decoder consumes their elements. The stream
reader still drains input within the frame limit to detect size errors.

```json
{"min_schema":1,"max_schema":1,"id":42,"request":{"op":"describe"}}
```

The response contains `schema`, the same `id`, and `result` with either `Ok` and the operation payload or `Err` and a stable failure code. Malformed envelopes fail the process. Domain failures are protocol responses, so callers must inspect both.

Failure codes are JSON strings (`"unsupported_schema"`, `"invalid_path"`
or `"rejected"`). An object such as `{"rejected":null}` is an invalid reply.

- `extract` takes a relative `file` and UTF-8 `contents`. The response lists dependencies.
- `edit` takes the original `contents` and one `update` from the plan. The response contains the proposed replacement.
- `releases` takes `datasource` and a single page of metadata as a string in `body`. It returns sorted raw versions.

Provider messages contain no grants. Do not forward authorization headers. Treat file contents and metadata as private. Callers must bound response sizes, validate replies, and reconstruct patches independently. There is no automatic discovery or execution of external plugins. The Rust Provider trait dispatches statically for trusted implementations.

## Rust client

`protocol::client::Client::connect` accepts a statically dispatched
transport implementing `Fn(&[u8], &mut Frame) -> io::Result<()>`.
It negotiates schema 1 with a capability query before accepting work.
The connected client implements the same Provider trait as Native.
Keep one client per session. The transport must isolate each exchange,
enforce a deadline and stream one response through the supplied writer.
Request and reply frames are each bounded to 16 MiB. Overflow poisons the
reply even if a transport ignores the write error. The frame writer caps
geometric growth at the wire limit even when chunks have irregular sizes.
Allocation failures and overflows release the buffered prefix. The client rejects
wrong IDs, schema mismatches, unrelated operations, cross-file extraction
results and unordered or duplicate releases. Both endpoints require each
release name to contain a non-whitespace character, have no controls and
occupy at most 512 UTF-8 bytes. They preserve internal spaces. The contract
applies to inventories, independently of planning order. Transport details
never appear in domain errors.

The client decodes the operation-specific reply expected by the caller and
checks the operation tag even when it follows the payload. It validates
each release before appending it. A bad name or ordering violation stops
JSON decoding immediately. Transport still receives a bounded complete
frame. A reader test leaves a 10,000-row suffix undecoded after an early
error.

### Focused inventory memory comparison

A local Linux debug harness compared the internally tagged client at
revision `f316afb8dac9` and the typed client in a single ohm-rust executable.
Each run started a fresh process, negotiated the four operations, received
an in-memory response with the operation tag last, and verified the result.
The figures are median process VmHWM across three runs per case. They
include the fixture and transport buffer and exclude the launcher.

| Response | Bytes | Internally tagged | Typed |
| --- | ---: | ---: | ---: |
| Reversed first pair followed by 262,144 copies of a one-byte name | 1,048,650 | 25,728 KiB | 3,524 KiB |
| 131,072 sorted six-digit names starting at 000000 | 1,179,714 | 14,916 KiB | 10,692 KiB |

Both clients rejected the first case and returned every name in the second.
These measurements cover the client decoder and synthetic transport only.
For an independent run build the [memory example](../examples/provider_memory.rs)
in debug mode on Linux with [ohm-rust first on PATH](../README.md).
Run it three times per mode in fresh processes
and compare the medians using the same toolchain and profile. The example
links only the selected checkout, so absolute process peaks may differ.

~~~sh
cargo build --locked --example provider_memory
for trial in 1 2 3; do
  target/debug/examples/provider_memory invalid
  target/debug/examples/provider_memory valid
done
~~~

These checks do not authorize proposed edits. Pass all edits through the
independent publication validator and never grant a provider SCM access.
The [client tests](../tests/protocol_client.rs) demonstrate a local
round trip and several rejected replies.

## Isolated protocol exchanges on Unix

Use `Client::connect(|request, frame| process::exchange(path, timeout, request, frame))`
with a supervisor-selected absolute path to a trusted, non-forking Renovo
binary. Each call starts the provider subcommand in an empty temporary
directory with a cleared environment, bounded stderr and a private
socket for stdin and stdout. A single deadline spans writes, reads and
exit. The transport reads at most one byte past the reply limit. It terminates
and waits for the direct child on failure. A failed delivery discards and
poisons the output frame even when a complete JSON prefix arrived before
the process failed. The client validates JSON after a successful exit.
Select a positive deadline no greater than 60 seconds.

The supervisor permits 64 KiB of diagnostics per process over a separate
socket. It reads at most one extra byte to detect overflow. Overflow or a socket
still open after exit invalidate the exchange, including a complete reply.
No diagnostic text reaches the client. Request and response I/O check this
socket at intervals of at most 50 ms within the original deadline.

Use one `process::Session` for the entire comparison, including negotiation.
It requires a regular executable without setuid or setgid bits. The session
checks device, inode, owner, group, mode, size and change and modification
times before and after each exchange. An observed change invalidates the
result and prevents automatic replay across deployments. Start a fresh
comparison after upgrading. The single-call `process::exchange` helper
creates a new session per call and cannot detect changes between calls.
Keep the installation and its parent directories immutable. Path checks
cannot rule out a transient substitution during process creation.

This adapter does not confine filesystem or network access, prevent
inherited non-CLOEXEC descriptors or manage descendants. Run it within a
provisioned sandbox when isolation is required. Never use repository
configuration to select the executable. The integration test exercises
negotiation and frames larger than a typical socket buffer.

The CLI uses `protocol::respond_reader` to decode directly from a bounded
64 KiB reader. It does not retain a second raw copy of the input during
dispatch. Each process handles one message. Before invoking a provider,
the decoder requires clean EOF after any trailing JSON whitespace. It
counts that whitespace toward the 16 MiB limit and reads at most one
extra byte. A second JSON value or a late input failure produces no reply.
The supervisor still supplies the deadline for a peer that never closes
its write side.

The CLI and `protocol::respond` encode replies into a bounded compact
frame. When escaping or repeated metadata would make the wire response
larger than 16 MiB, the transport receives a single correlated rejection.
Malformed requests produce no response frame. The lower-level `handle`
function returns a typed value for in-process use and does not serialize
it. These wire limits do not bound memory inside the provider itself.

## Compatibility across builds

`python3 -B scripts/wire.py BINARY [BINARY ...]` exercises the same
independent client against one or more trusted, operator-provisioned
executables. Run this on a disposable host without credentials. Each
request has a clean environment, empty temporary working directory and
a 15-second timeout. The fifteen vectors cover all four operations,
inclusive version ranges, old-only and future-only offers, reversed
bounds, large unsigned IDs, invalid paths, malformed content and invalid
messages. Three cases reject negative zero in the unsigned request ID
and schema bounds. Replies are compared as parsed JSON, so whitespace
can change. Tests reject a partial response to an invalid envelope.

On 2026-12-29 seven local development builds passed the original twelve
cases for a total of 84 exchanges. They used schema 1 and produced both
pretty and compact responses. No second protocol schema or released-client population has
been tested. The packaged binary rehearsal repeats all fifteen exchanges.

Use `scripts/wire.py --strict BINARY` for current v1 implementations.
It adds three invalid frames with unknown fields on the capability
query, update and nested dependency. The pinned adapter and Rust CLI
must reject all three without a reply. Older binaries can still run
the fifteen-vector baseline for migration measurements. The receiving
Rust client also rejects extra fields on extracted dependencies.
Strict decoding is local to the provider protocol. It does not change
how unrelated stored repository snapshots are decoded.

## Process interoperability

The [Unix process contracts](../tests/provider_interop.rs) compare the
installed test executable's schema v1 replies with native calls for an
Actions workflow. A grouped edit updates repeated action references and an
ARM runner, preserves script text and pinned commits, rejects stale edits
and produces an empty second plan. Catalog identity, policy and planning
remain supervisor responsibilities.

The same test runs the [GitLab replay fixture](../fixtures/gitlab-replay.json)
through a separate `scm` subprocess and compares its output with the
in-process reconciler. Sending the replay object to the provider process
must fail. Schema v1 carries no SCM operation or publication approval.

## Offline provider comparison

Run `renovo check-provider /absolute/path/to/trusted/renovo < fixtures/mixed.json`
on Linux. The absolute executable must be trusted. It receives every supplied
file, including files with zero native matches. Use a minimal snapshot without
secrets. This process transport is not an isolation boundary.

After checking the executable and starting the transport deadline, the
controller calls `audit::prepare` before negotiation. It extracts natively,
plans from the supplied offline catalog, rejects warnings and rehearses
every edit locally. Invalid input, missing required metadata and native edit
failures send no frame, including `describe`. The local pass discards
temporary replacements after each group. A valid comparison replays those
edits to check the peer's intermediate bytes without retaining a copy of
each manifest version.

The peer must match ordered extraction for every supplied file, even if all
updates are disabled. A valid policy with no eligible dependencies needs no
release entries and sends no edits. A rule re-enabling an update restores
the offline catalog requirement. The controller never calls the peer's
`releases` operation during this comparison.

A group can combine a local custom manager with a native edit of the same
manifest. The controller checks the complete patch in planner order and
again with native edits first. The final file maps must agree exactly.
An overlapping edit or a custom match that depends on the old native pin
can therefore fail before negotiation. Only native edits run on the peer,
starting from the original manifest and carrying forward earlier native
edits. The peer sees original comments but never receives a local custom
replacement through the intermediate contents. Custom-only groups still
count in the report and send zero edits. The custom dependency count
remains separate from the native count.

No config, presets, release index or publication policy
are sent separately to the peer. Invalid plans, warnings, timeouts, divergence
and budget exhaustion fail the command without emitting a partial report.
The comparison keeps original extraction positions for Bun wire identities
and uses the same workspace discovery and policy as the CLI planner. A
[skipped internal alias](workspaces.md#internal-npm-dependencies) contributes
to the native extraction count without requiring a release or an edit.
Enabling internal updates restores the metadata requirement.

A comparison admits up to 256 files and 1,024 native edits. A successful
mixed-fixture comparison covers two managers in one group. It does not imply
registry, schema or provider compatibility outside the exercised operations.

Blocking Unix sockets receive a timeout based on the remaining exchange
deadline before each read or write. An expired socket timeout can surface
as `WouldBlock`. The adapter normalizes it to `TimedOut` on these blocking
operations. A peer that neither accepts a large write nor produces a reply
must be terminated and reaped. The timeout also covers a peer that sends a
complete frame but delays exit. The local interop suite passed ten consecutive
runs after a timeout surfaced as `WouldBlock` on a loaded host.

### Process loss during a comparison

`check-provider --recover EXECUTABLE` allows one replay across the entire
audit. Use this option only with trusted, side-effect-free peers. The CLI
uses one 60-second transport deadline for negotiation and all subsequent
calls, including recovery. A replay requires a fully sent request, EOF
without a single response or diagnostic byte and a reaped child terminated by a signal.
It uses the same bytes and request ID in a new directory and process.
There is no retry for an ordinary error exit, a partial reply, a timeout
or an ambiguous transport failure. The default is still one attempt.
The transport cannot determine whether the peer processed a lost request.
It must never be used to retry publication or credential grants.

On Linux the CLI checks for inheritable descriptors beyond standard I/O
before starting an audit. Embedders must control descriptor inheritance
themselves. The process and its executable must still be trusted.
