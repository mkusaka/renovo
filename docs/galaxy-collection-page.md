# Galaxy V3 collection: one observed page

This is a source observation for `community.kubernetes`, not a complete
registry catalogue. The unmodified page has three rows and reports a
count of three, **but it also has a next link**. The source read only
the supplied page. The next and last links remain in the receipt, unvisited.
A page-level decision does not establish which releases exist off page.

The [comparison](../scripts/galaxy_collection_page_source.py) pins
the project, version page and three detail responses from
`lib/modules/datasource/galaxy-collection/__fixtures__/` separately.
The actual manager extracts one quoted version from a synthetic root
`requirements.yml`. The upstream datasource and schemas see only the
five fixed responses in memory. After lookup, any eligible literal edit
is made in a disposable file; a second scan has no further ready edit.
Download URLs and artifact digests are observed metadata only.

## Capture history

The first harness (`3615536d`, 2027-01-02T02:22:48Z to 02:22:55Z)
stopped at the first lookup, before any in-memory API read or completed
lookup. It compared the raw registry default ending in `/api/`
instead of the value `/api` supplied by the source registry resolver.
The first invocation produced no usable result (stderr SHA-256
`57225933f48d45ef131645d8f372bd681884221be7da5fc042a3fb0303bc3b17`).
The one-character correction (`ce5c2d69`) retained the five response
URLs, fixture bodies, decision checks and file permissions.

## Source decisions within this page

Fixed clocks are lookup inputs, not retrieval dates. The effective delay
includes the configured buffer when a minimum release age is enabled.
The clock moves one second between `before` and `after` because the
upstream timestamps have subsecond precision.

| Case | Initial | UTC epoch | Delay (s) | Page result | After edit |
|---|---|---:|---:|---|---|
| current | 1.2.1 | 1683665849 | 0 | No update | Unchanged |
| patch | 1.2.0 | 1683665849 | 0 | 1.2.1 patch | 1.2.1 |
| major | 0.11.1 | 1683665849 | 0 | 1.2.1 major | 1.2.1 |
| before | 1.2.0 | 1683665849 | 88200 | 1.2.1 pending | Unchanged |
| after | 1.2.0 | 1683665850 | 88200 | 1.2.1 patch | 1.2.1 |
| zero | 1.2.0 | 1683665849 | 86400 | 1.2.1 patch | 1.2.1 |

[Recorded output](../fixtures/galaxy-collection-page.reference.json)
SHA-256 `680c0c76071859c28fc4c32c996b5c128da76a54d67c8151f0f82e0e190cb106`.
From 2027-01-02T02:43:48Z through 2027-01-02T02:43:57Z: 6 initial lookups,
4 edits, 6 fresh lookups and 60 in-memory reads across
five distinct URLs. Request order is not significant for concurrent
detail retrieval; the ordered release list and request multiplicities
are retained. Node 24.22.3, Renovate `f9ee0f07010bbb1d12c10a3119d24c4d916ff114`.

```sh
python3 -B scripts/galaxy_collection_page_source.py \
  --node "$NODE" --reference-root "$RENOVATE" \
  --verify fixtures/galaxy-collection-page.reference.json
```

No registry traffic, pagination, archive download, Ansible execution,
project code, lock generation, staging or remote write is exercised.
This comparison alone neither changes native behavior nor authorizes
treating the supplied page as a full catalogue.
