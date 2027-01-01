# Ordinary npm packument observations

This comparison uses two pinned historical response bodies, not a live
registry or a package installation. A packument is the per-package JSON
with all known releases, dates and tags. Selection is not equivalent to
taking the largest version in a list.

* `q`: 74 archived versions. The `latest` tag is 1.4.1 whereas `future`
  points to 2.0.3; one release is a prerelease.
* `coffeelint`: 72 archived versions, including a deprecation notice for
  1.15.1 and millisecond publication times up to 1.16.0.

The manifest, clock and public HTTP cache-control header are synthetic.
The comparison replaces only the npm HTTP JSON read. It checks the
package URL and invokes the original response schema and datasource,
`extractPackageJson`, `lookupUpdates` and `updateDependency` in memory.
The original module reads the archive-derived object, not a list of
preselected candidates. No workflow, endpoint, installer, solver,
repository code, lock worker or branch operation runs.

Nine ordinary package.json files contain 11 exact pins. The cases cover
below, at and above the latest tag; a clean and an already deprecated
current; two files combining dependencies and devDependencies; and an
age threshold on either side of the fractional-second timestamp.
Each initial and fresh lookup is repeated with a projection retaining
the name, versions, deprecation notices, upload times and tags. The
comparison checks those selection fields and the edits, not equality of
repository, engine or tarball metadata omitted from the projection.

The source fixture must record every HTTP substitute request, the
observed filter options, lookup decisions, each intermediate and final
buffer, and the fresh lookup with no ready update. The group name is a
policy input; no source branch generation or pending-status presentation
is inferred from those lookups.

## Source verification

Source and native observations are pending.
