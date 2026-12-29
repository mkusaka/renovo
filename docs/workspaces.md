# Workspace diagnostics

`renovo plan` reports a `workspaces` array when a snapshot declares an npm
or Cargo workspace. The graph uses only the supplied manifest strings. It does
not read directories, resolve symlinks, run a package manager, or fetch
metadata. A checkout adapter must supply validated regular files.

For example, with these two paths in `files`:

```json
{
  "apps/package.json": "{\"workspaces\":[\"packages/*\"]}",
  "apps/packages/web/package.json": "{\"name\":\"example-web\"}"
}
```

The workspace entry is:

```json
{
  "manager": "npm",
  "root": "apps",
  "manifest": "apps/package.json",
  "lockfile": "apps/package-lock.json",
  "members": ["apps/packages/web/package.json"]
}
```

`root` is repository-relative, with `.` for the repository root. The
declaring manifest is separate from its children. `lockfile` is the
conventional path for the given manager and can be absent. Mixed npm and
Cargo projects in one directory have independent entries. Ordinary nested
manifests do not create a workspace implicitly.

## Matching and completeness

- npm accepts `workspaces` as an array or an object with a `packages`
  array. Patterns are applied in order, and a leading `!` excludes a match.
- Cargo uses explicit `workspace.members`, then `workspace.exclude`.
  A member's explicit `package.workspace` may point to an ancestor in the
  same snapshot using dot components. It must agree with observed ownership.
  Implicit path-dependency membership is outside the current model.
- Match directory paths using case-sensitive `*`, `?` and recursive `**`.
  A single star does not cross a slash. Paths are rooted at the declaring
  manifest's directory. The matcher ignores descendants of `node_modules`.
  Absolute paths, parent traversal in globs, backslashes, brace expansion,
  character classes and conflicting claims are rejected.
- A positive selector matching no observed manifest or an unresolved
  explicit Cargo parent generates a warning. Capturing only some of a
  wildcard's matches can still leave a partial graph without warnings.
  A complete source snapshot is essential before acting on membership.
- Limits are 16,384 manifests, 256 roots, 4,096 patterns, 512 bytes per
  pattern and four million potential pattern/manifest pairs.

## Execution boundary

Membership is diagnostic. Job partitioning still uses manager and manifest
parent. A workspace declaration grants no credentials, additional files,
shared writable directory or permission to regenerate the shared lock.
Package manager execution for multi-manifest workspaces requires separate
validation of the full input set and the resulting shared artifact.
