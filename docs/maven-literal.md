# Ordinary finite Maven coordinate metadata and literal observation

The existing reviewed Maven/POM profiles and timestamp comparator remain
separate. This ordinary source fixture uses the existing synthetic `org.example:fixture`
metadata, canonical triplet POMs and exact individual versioned POM
`Last-Modified` dates (or explicitly missing); the complete version roster
is supplied in memory. No real registry, POM download, build, resolver,
project code, lockfile or publication. The pinned upstream manager extracts
one direct literal dependency from a disposable root `pom.xml`, uses its
actual Maven datasource and full lookup path, calls the literal update helper
and looks it up again.

Actual source-only `ea7b75b4` on pinned upstream and Node24.22.3:
12 conditions, 24 initial/fresh lookups, 89 intercepted in-memory text requests,
7 exact edits, 5 initial no-edit; fresh no ready, three pending (below exact age,
newer upper candidate while applying older ready, missing timestamp). 99s
held, 100/101s eligible, 404 upper candidate rejected while eligible lower
candidate remains, 404-only no edit. Every source candidate and literal byte
was independently checked against the synthetic roster, current version,
version order and actual ready selection. Canonical `Last-Modified`, not
aggregate metadata `lastUpdated`, supplies age. Raw actual SHA256
`a67fe4e33c54423cc2bb95f3785272da6f6ac0890992cba235a75d90f6b2b060`.

```
python3 -B scripts/maven_literal_source.py --reference-root "$REFERENCE" --node "$NODE" --verify fixtures/maven-literal.reference.json
```

Native ordinary plan/patch/replan is verified in the combined exact source
`25515d375d59ba60b0365e5c78082e2848981ec69aac7fb5d2294f4e17f94dfb`.
The `maven_literal` snapshot field carries the same complete coordinate/POM
observation shape as the read-only review. The exact current manifest and
its separately recorded digest, observation age, explicit Maven versioning,
required timestamp policy and matching configured minimum age/buffer are
checked. This finite adapter projects only stable triplet versions and
individual POM dates to the existing literal planner. A 404 is excluded,
missing candidate date remains held with the existing ordinary warning;
403, incomplete/stale or noncanonical reviewed observations are not
interpreted. It is a single root literal dependency, no additional
manifest or preset/manager/rule age override. A new report after a patch
contains the same observed page mapped to the exact new manifest bytes.

Official stable 1.101.0 local direct regression matched all 12 fixed
source profiles and 7 exact edits, zero ready on fresh. The independent
release CLI compared 31 ordinary plan/patch/fresh operations, 31 prior
label-route stdout pairs unchanged, and the source fixture reproduced
byte-for-byte. Source reports three pending versions; ordinary CLI does
not expose all raw pending metadata, so pending reporting is not claimed.
The 89 source HTTP-shaped in-memory reads and real literal helper remain
separate from any actual external registry. General Maven
ranges/inherited properties/settings/profiles, incomplete or ambiguous
metadata, alternative registries, runtime/solver and lock/artifact authority
remain out of scope. The existing reviewed metadata command is unchanged.
