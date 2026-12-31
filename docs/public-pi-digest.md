# Read-only digest replay for Pi

Run the opt-in replay with the hash-checked
[public corpus](public-replay.md#stage-the-public-inputs), prepared pinned
Renovate checkout and trusted Renovo executable.

```sh
python3 -B scripts/public_pi_digest.py "$SNAPSHOTS" \
  --root "$RENOVATE" --binary target/release/renovo
```

The replay reads the unchanged Pi configuration and workflow. Pinned
Renovate extracts the three annotated SHA pins and compares the original
policy with an explicit age and group projection for digest refreshes.
Renovo checks the original policy with the best-practices inspections
and requires `review-digest` to refuse that full policy for each pin.

The projected native reviews bind each workflow's exact bytes, tag, current
SHA and occurrence count to a synthetic target SHA. Four timestamp cases
per action cover missing metadata, one second below the effective age,
the exact cutoff and one second after it. The effective threshold is
seven days plus thirty minutes. All twelve projected policy reports must
match pinned Renovate. The comparison checks only the supplied age, group
and review identity. It does not look up commits, determine whether
a release exists, test automatic initial pinning, produce a patch or
authorize publication.
