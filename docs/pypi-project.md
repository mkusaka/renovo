# PyPI project JSON for ordinary Python pins

This comparison is about a release's first upload and whether an upgrade
crosses into a deprecated release. It is separate from listing installable
versions. The existing registry inventory can list a version with an
available file even if another file was yanked.

[Source replay](../scripts/pypi_project_source.py) uses the pinned
Renovate PyPI datasource and three original managers. Each input contains
one ordinary `==X.Y.Z` pin in `requirements.txt`, `[project].dependencies`
in `pyproject.toml`, or `[packages]` in `Pipfile`. The initial request
receives the archived project JSON. The fresh request uses its compact
representation, checked against the same source schema. Both routes
must return the same releases and metadata. The worker writes its edit
only to the temporary manifest. A case with no ready update is read
again without changing the file.

| Profile | Project | Current | Fixed input |
| --- | --- | --- | --- |
| Earliest | numpy | 1.5.0 | 10 days; the first listed file of 1.5.1 was not its first upload |
| Ordinary | azure-cli-monitor | 0.1.5 | Original project |
| Age | azure-cli-monitor | 0.1.4 | 3 days; 0.1.6 has one yanked file, 0.1.7 was just uploaded |
| Latest mixed | azure-cli-monitor | 0.1.5 | Also mark the first file of 0.1.7 yanked |
| Current mixed | azure-cli-monitor | 0.1.6 | The same modified response, but current itself has a yanked file |

The last two profiles are synthetic controls. The 0.1.6 file flag is
already present in the pinned test data. None of these flags describe
the live registry. The simulated clocks are 2014-08-02 UTC for NumPy
and 2018-05-23 UTC for the Azure fixture. No package installation,
network, project code, solver, lock update, branch or publication is
involved. Neither the Simple API nor general PEP 440 parity is implied.

```sh
python3 -B scripts/pypi_project_source.py \
  --reference-root "$REFERENCE" --node "$NODE" \
  --verify fixtures/pypi-project.reference.json
```

Source and native verification are pending.
