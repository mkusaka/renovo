# Provider protocol v1

Use `renovo provider` with one JSON request on stdin. End the message with EOF. The envelope carries inclusive minimum and maximum schema numbers plus an unsigned correlation ID. An unsupported range is rejected before dispatch. Each invocation is independent and accepts up to 16 MiB. Start with a capability query.

```json
{"min_schema":1,"max_schema":1,"id":42,"request":{"op":"describe"}}
```

The response contains `schema`, the same `id`, and `result` with either `Ok` and the operation payload or `Err` and a stable failure code. Malformed envelopes fail the process. Domain failures are protocol responses, so callers must inspect both.

- `extract` takes a relative `file` and UTF-8 `contents`. The response lists dependencies.
- `edit` takes the original `contents` and one `update` from the plan. The response contains the proposed replacement.
- `releases` takes `datasource` and a single page of metadata as a string in `body`. It returns sorted raw versions.

Provider messages contain no grants. Do not forward authorization headers. Treat file contents and metadata as private. Callers must bound response sizes, validate replies, and reconstruct patches independently. There is no automatic discovery or execution of external plugins. The Rust Provider trait dispatches statically for trusted implementations.
