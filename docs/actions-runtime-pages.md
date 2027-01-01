# Supplied release pages for setup action runtime pins

The [existing runtime comparison](../scripts/actions_runtime_oracle.py)
checks extraction and version rendering for GitHub Actions. It does not
pass a GitHub release page through the source lookup and replacement
worker. The [additional comparison](../scripts/actions_runtime_pages_source.py)
covers **one manager** and three distinct `uses-with` inputs. It tests a
runtime update while keeping the sibling `uses` tag, quotes, spacing and
trailing comment unchanged.

| Step | Runtime field | Package / versioning | Synthetic starting pin |
| --- | --- | --- | --- |
| actions/setup-node@v5 | node-version | actions/node-versions / node | 20.0.0 |
| actions/setup-go@v5 | go-version | actions/go-versions / npm | 1.23.1 |
| actions/setup-python@v5 | python-version | actions/python-versions / npm | 3.11.4 |

## Original source comparison

The workflow shape comes from the existing offline comparison. The
GitHub GraphQL record shape and the extractor rules come from the pinned
Renovate source. **All release trains and their dates are synthetic**,
not a catalog of published versions. The clock is 2024-10-01 00:00 UTC.

Each train contains a current pin, a plain next patch, a newer release
with **two decimal builds**, a draft and two labels outside the source
extractor grammar. The builds normalize to the same numeric triple. The
first one has a later date. Its build number is lower for Node and higher
for Go and Python. The second one is unflagged and old enough to pass the
age rule. Selecting by suffix or applying age and stability filters before
the source's duplicate removal could therefore choose a different update.

Four cases per input exercise stable selection, a
source prerelease flag on the newer build, explicit acceptance of that
flag, and the same build still within a three-day age plus a thirty-minute
buffer. The transport supplies an in-memory first and final page. The
worker must re-extract both the action and runtime before and after a
single input change, while only the runtime is looked up. A missing
Actions lockfile is held constant. The source-side `doAutoReplace`
edit is checked against the file in its own disposable directory.

No action is run. This does not check the release history or update of
the action tag itself, the presence of a runtime in a published catalog,
general YAML interpretation, lockfile-managed digests, runtime installation,
publication or a real service connection.

Source and native comparisons are pending.
