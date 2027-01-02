# Fixed ordinary JSONata terminal array positions

Source: Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`, fixed Node 24.22.3, pure JSONata extraction / in-memory npm lookup / scratch literal replacement and fresh plan. Source fixture `fixtures/custom-jsonata-index.reference.json` SHA-256 `5a912dca86cae7e546e81dfef7933e9fabbcec354dea98209b30026caa9c4335`. No actual registry, project, package manager, provider, workflow, worker, PR, or remote operation.

The comparison has nine cases: five ordinary selections, ten in-memory lookups, four exact byte edits and fresh no-op confirmations, one already-current no-op, two empty selectors, and two source extraction-only observations held by Renovo (intermediate array traversal and terminal nonarray). Root and nested paths, quoted keys, and explicit projections are represented. No arbitrary JSONata evaluator is added. The accepted selector has one terminal canonical decimal array index from 0 to 4095 after an object-only path or root; only a single selected object goes through the existing metadata/span checks. Missing path or out-of-range index is empty. Existing unindexed paths and terminal string filters retain their existing semantics.

Native measured commit `0865c8649cd33b2f6fe58f9040b09456270a3f28c571627e275f94ba4c918c64`: pinned official Rust 1.101.0 offline standard Cargo runner, 40/40 passed across custom_biome, custom_docker, custom_json, custom_json_records and custom_manager, zero failure/ignored/filtered, strict Clippy and debug build passed. Independent native CLI compared all nine source cases (five ordinary, four exact edits, two empty, two held). Source runner and CLI comparator remain separate:

```
python3 -B scripts/custom_jsonata_index_source_oracle.py --reference-root "$REFERENCE" --verify fixtures/custom-jsonata-index.reference.json
python3 -B scripts/custom_jsonata_index_native_oracle.py --binary "$RENOVO"
```

Durable recovery evidence `c-evidence/jsonata-index-0865c864`: original native SHA-256 `b678baedad2aebee9c8364ba736e3b0e750ffd0ab4ce207b40304f4cffe3583e`, gzip SHA-256 `a5a60b9caa5af04431746f10ff49cd753176523801d5980b5214c7e66c154c8f`, 14,955,011 bytes; independent decompression byte comparison and SHA match. Own compiler outputs cleaned (733.7 MiB). No scope expansion or authority change.
