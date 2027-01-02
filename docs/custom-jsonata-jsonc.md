# Fixed ordinary JSONata JSONC catalogs

Source: Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, fixed Node 24.22.3. Pure structural extraction, in-memory npm lookup and scratch literal update/replay; no real registry, package manager, project, workflow, provider, worker or remote action. Fixture `fixtures/custom-jsonata-jsonc.reference.json` SHA-256 `2cf3e06e3c23e6c3e1de9127f4559e7f0aa73dc3ec2faa94a95bb0a029a15ac7`: six source cases including five ordinary dependencies, ten in-memory lookups, four exact edits followed by fresh no-op, one already-current no-op and one empty path. Line/block comments, CRLF, UTF-8, literal comment-looking string text, trailing commas, root/direct/projected and terminal indexed selectors all retain exact unrelated bytes.

The native parser shares the existing offset-preserving Biome comment/terminal comma masker only when a structural custom JSONata manager matches an explicit `.jsonc` file. Both parsed and original byte spans are checked before the existing literal update. Other files use the previous strict JSON grammar. No broader JSON5 or arbitrary expression support, new runtime access, or authority change is implied.

Native measured commit `9c02e019634e4d313e5aff977ce71f682b67ecfffe3efeea2b64c5ec725ef4ab`: fixed official Rust 1.101.0 standard Cargo offline runner, 41/41 passed (custom_biome 2, custom_docker 6, custom_json 5, custom_json_records 15, custom_manager 13), zero failures/ignored/filtered out; strict Clippy and debug build passed. Independent native six JSONC source cases agree exact extraction/plan/patch/fresh; all nine previously fixed terminal index cases independently repeated successfully (four edits, two empty, two held). The existing source and native comparators remain separate:

```
python3 -B scripts/custom_jsonata_jsonc_source_oracle.py --reference-root "$REFERENCE" --verify fixtures/custom-jsonata-jsonc.reference.json
python3 -B scripts/custom_jsonata_jsonc_native_oracle.py --binary "$RENOVO"
python3 -B scripts/custom_jsonata_index_native_oracle.py --binary "$RENOVO"
```

Durable evidence `c-evidence/jsonata-jsonc-9c02e019`: original native SHA-256 `032495b52e5f7d8fb05c440f98c3e0776a5d8f617c92bc52cda97c35f2328f5f`, gzip SHA-256 `d8e8731362a85fbf89153345ed0af2305294920a87efd28ebbd13cb364fe0232`, archive 14,965,302 bytes, independent decompression byte comparison and SHA match; own compiler output cleaned (733.7 MiB).
