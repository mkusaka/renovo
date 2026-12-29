# Offline provider contracts

The extraction API accepts a repository-relative path and UTF-8 text. The caller supplies a release map keyed by datasource and package name. No provider invokes an interpreter, contacts a registry, reads credentials, resolves a workspace, or generates a lockfile. The current implementation supports the following literal forms.

| Manager | Manifest | Example lookup key | Coverage |
| --- | --- | --- | --- |
| npm | package.json | `npm:@org/widget` | Top-level dependencies, devDependencies, optionalDependencies, peerDependencies. JSON is validated and byte offsets preserve surrounding formatting. |
| bundler | Gemfile | `rubygems:rack` | A single quoted gem name and one quoted version on a line, including a pessimistic operator. No Ruby evaluation. |
| dockerfile | Dockerfile or Containerfile | `docker:example/app` | Literal FROM image tags, optional registry port and stage alias. |
| cargo | Cargo.toml | `crate:widget` | Normal, dev and build dependency tables at the top level or under workspace. Renamed packages use the package field. |
| github-actions | .github/workflows/*.yml or *.yaml | `github-tags:org/tool` | Block-style job or step uses entries pointing to a remote repository. The repository key excludes the action subdirectory. |

All providers require a full three-component SemVer literal after removing supported prefixes. The editor matches the original dependency identity, preserves its operator or tag prefix, and rejects stale or ambiguous locations. A job partition only describes intended work. It does not create an isolated operating system environment.

## Known limitations

- Unsupported paths, expressions and constraints can yield no matches. An empty result does not establish a complete scan. Never prune existing branches based on this output.
- npm aliases, workspace references, URLs, overrides and compound ranges are unsupported. JSON escape sequences in a version are not decoded for editing.
- Gemfile, Dockerfile and Actions readers are line-oriented and may miss declarations or match text in embedded literals. They are not complete parsers. Review changes before use.
- Docker digests, platform flags, variables and distribution suffixes do not have native version semantics.
- Cargo target-specific dependencies, alternate registries, Git, local paths and workspace inheritance at the consumer site are skipped.
- Actions commit SHAs, major-only tags, local actions and expressions are skipped. A release list must use the same tag naming convention as the existing reference.
- Multiple identical references within one file cannot be edited independently. Manifest edits do not guarantee a resolver can install the new version.

The integration test in `tests/contracts.rs` supplies one manifest per manager and groups all five updates. It checks job separation, exact edits, rejection of stale updates, re-extraction and a second plan with no changes. This is an offline contract test, not an upstream equivalence result.
