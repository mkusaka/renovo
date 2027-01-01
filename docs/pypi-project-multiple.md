# Two ordinary PyPI pins in the same Python manifest

A release with a yanked file, or one that has just landed, can delay
one dependency while another is ready. The useful question is which
lines change, what is left untouched and whether the next scan finds
any more ready changes. The [single-pin comparison](pypi-project.md)
cannot establish those properties for shared manifests.

The [source driver](../scripts/pypi_project_source.py) has an optional
`--multiple` mode. It runs the pinned extractors on the entire file. In
the order of the extracted dependencies it runs the real lookup against
the two archived project responses, invokes `doAutoReplace` for each
ready update using the extracted index and compares the written file
with the buffer after each edit. A fresh extraction and lookup covers
**both** dependencies even when one or neither changed.

These are the inputs, not an assertion about upstream branch grouping:

| Profile | First declaration | Second declaration | Minimum age |
| --- | --- | --- | --- |
| Age | numpy 1.5.0 | azure-cli-monitor 0.1.4 | 3 days |
| Reverse, no final newline | azure-cli-monitor 0.1.4 | numpy 1.5.0 | 3 days |
| Latest mixed | azure-cli-monitor 0.1.5 | numpy 1.5.0 | unset |
| Current mixed | numpy 1.5.0 | azure-cli-monitor 0.1.6 | unset |
| No-ready control | numpy 1.5.1 | azure-cli-monitor 0.1.5 | 3 days |

Each profile is expressed as exact `==` pins in `requirements.txt`,
`[project].dependencies` and `[packages]`. All use the same group name
and `separateMajorMinor: false`, with the clock fixed at 2018-05-23
00:00 UTC. As in the single-pin input, azure-cli-monitor 0.1.6 has a
yanked file in the archived fixture. Both mixed controls also mark the
first file of 0.1.7 as yanked synthetically.

Initial lookups consume the full archived bodies and fresh ones the
compact projection after comparing both with the upstream schema.
The multi-pin receipt references the single-pin fixture by SHA-256
only after every project projection and raw datasource result matches.
It records the current, ready and pending results from each new lookup.
No network, package installation, project code, solver, lock operation,
Git write, branch or publication is involved.

Source and native verification are pending.
