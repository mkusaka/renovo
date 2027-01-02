# Ordinary finite Packagist P2 archive and Composer literal source

The native existing Packagist label-only reader remains distinct. This
fixed-archive comparison uses the pinned `mailchimp-api.json` and
`mailchimp-api~dev.json` minified P2 pages, complete observed 19 stable
and three development rows, and the pinned spec's synthetic metadata-url
response. The actual source reads the index and both P2 pages via the
process-local in-memory adapter. One disposable root composer.json has
one exact `require` or `require-dev` dependency (2.5.1–2.5.4), no PHP
platform constraint, alternate repository, alias, range, lock file,
Composer/PHP execution, project code, external network or publication.

The actual source default `update-lockfile` policy still changes these
exact manifest pins when the new selected version is outside the pin.
All candidate stable triplet labels above these currents have supported
exact dates; historical short labels are strictly lower and the three
`dev-` labels are not selected. The archive explicitly supplies every
raw `time`, but actual source timestamp validation removes `dev-master`
whose 2021 timestamp lies outside the fixed 2019 clock + one-day limit.
No fabricated date is substituted. The observed PHP requirement is
`>=5.3` on each source release after inherited minification fields,
not evaluated against any runtime/platform. General PHP constraints,
minified records with missing supplied stable version/time, or other
published-time/abandonment cases remain separately unmeasured.

Initial source-only 1fc6a38e executed all 12 cases and raw source rows.
Its independent checker then stopped because it expected a timestamp
field on the future dev row. Original full stderr/raw SHA256
`8877df0b29809ab5f59228a5d322799d4ae1f557867eb381ee68ffea490e8e35`,
losslessly retained in `ordinary-reference-evidence/independent-1fc6a38e-packagist-first-checker.log.gz`.
The pinned source date validity window was independently checked on all
captured rows and only the checker changed (7a7a6472). Exactly one
unchanged input/worker re-observation passed; full raw source rows equal
the first complete capture byte-for-structured-value. Actual fixed
12 conditions, 24 lookups, 72 intercepted requests, 8 ordinary literal
edits, four initial no-edit, fresh ready0 and four pending. One-second
before exact minimum age+buffer the source selects the lower 2.5.3,
then pending2.5.4; at the exact boundary selects2.5.4. Explicit zero
buffer and disabled age each select2.5.4. Source exact fixture SHA
`4858c1bc132ffd5d83195f5bd30d484d0299e3906aa02f12e75bef17fd31a655`.

```
python3 -B scripts/packagist_p2_source.py --reference-root "$REFERENCE" --node "$NODE" --verify fixtures/packagist-p2.reference.json
```

Native supplied `packagist_p2` ordinary offline plan/patch/replan is
verified at integrated source tree
`a745e78a7a6cc27f729cc25e94ded55e4714903b5d598bf4b8c643b20f641942`.
The field binds the exact default registry index URL, stable and dev
page URLs, the supplied explicit-version/time minified record shape and
current single manifest owner, with an exact observed clock. Existing
label/inventory readers are unchanged. Only canonical full stable
triplets can be selected; short historical labels are compared and
must be strictly below the current, and dev rows are observed but not
eligible. No general minification, alternate repository, platform,
metadata cache/feed freshness, lock or runtime is inferred. Actual
one Rust test covering all12 passed; independent release comparison
matched all 8 exact edits and 12 fresh plans (32 CLI total), prior
label-route 32 stdout pairs and four prior inventory command pairs
identical, including the unchanged dev inventory. Source pending4
remains separately recorded, not claimed as CLI pending representation.
The complete fixed source observation and native comparison also passed
again in the integrated 133-stage ordinary replay.
