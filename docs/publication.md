# GitHub draft boundary

An operator can call `renovo github-draft` for a commit already staged by an independent writer. The input is one private JSON object on stdin, capped at 16 KiB. All fields must come from a trusted supervisor. A repository snapshot or worker cannot authorize this operation.

- `repository` identifies a GitHub.com owner and repository with canonical capitalization.
- `base` is a simple branch name without slashes. `revision` is its approved full lowercase SHA-1.
- `tree` is the approved tree ID from the local branch plan. `commit` is the exact staged single-parent commit ID.
- `bearer` is an ephemeral repository-scoped credential for reading contents and creating pull requests. Never pass it via arguments, repository files, environment, or logs. This process has no need for registry or Git write credentials.

The publisher verifies commit ancestry and tree, queries both open and closed pull requests and rechecks both refs before creating a draft. An exact existing open PR returns its number without a write. Closed, conflicting and ambiguous results fail. It never updates, closes or merges. Failed responses may follow a successful write. Retry with identical approval to reconcile. Check the remote state manually if reconciliation fails. GitHub does not offer a transaction spanning ref inspection and draft creation. If a ref moves during creation, the postcondition can detect the mismatch but cannot undo the write.

Transport uses a fixed HTTPS host, no inherited curl configuration, redirects or proxy environment, bounded responses and a header pipe. The local tests exercise simulated REST responses. No live PR, credential or repository was used for these tests. This command neither uploads Git objects nor provisions the independent writer.

The offline SCM join supports snapshot fields from GitHub, GitLab, Gitea
and Forgejo. See [publisher state](lifecycle.md). Draft creation is limited
to GitHub.com. The publisher requires a separate approved repository scope.
It never receives the registry broker's grants.
