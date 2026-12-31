# Repeated public shadow replay

On Linux, supply a trusted executable and the exported 16-pair public
shadow corpus. Use the following command from the repository root.

```sh
python3 -B scripts/public_shadow_soak.py "$PUBLIC_SHADOW" --binary "$RENOVO"
```

The default is 30 sequential passes, paced at least 20 seconds apart
with a final interval. A slow pass can extend the run. Per-planner limits
come from the normal shadow audit. Set `TMPDIR` to a trusted temporary
volume with enough free space if the default is constrained. The check
uses the approved corpus digest and its example budgets. Each pass
verifies the executable identity, confirms the corpus before and after
replay, checks the normalized reference and compares exact report hashes
against the first pass. It emits aggregate counts, elapsed time, RSS
and descriptor measurements. Failed runs emit a generic diagnostic.

The 600-second local trial used binary SHA-256
`489d3fa17d882e70fc18f6c5fc0e2b19ea4c511ef3e6d68fbb99fd902e3291df`
and public corpus commitment
`1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be`.
It completed 480 audits with zero descriptor drift from four open
descriptors. Peak child RSS and peak no-op launcher RSS both reached
19,636 KiB. The median of case medians was 2.112 ms and the slowest case
median was 697.513 ms. This was a local fixture rehearsal and supplies
no deployment approval or persistent worker memory claim.
