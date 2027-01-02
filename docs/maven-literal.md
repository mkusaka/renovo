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

Native ordinary plan/patch/replan is not yet verified. General Maven
ranges/inherited properties/settings/profiles, incomplete or ambiguous
metadata, alternative registries, runtime/solver and lock/artifact authority
remain out of scope. The existing reviewed metadata command is unchanged.
