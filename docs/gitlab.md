# Inspect a GitLab.com merge request

Use `renovo gitlab-status` in the trusted supervisor with a private input pipe. Supply exactly one JSON object, up to 16 KiB. The GitLab approval adds a required numeric project ID to the GitHub approval fields. Keep this object separate from repository files, worker input, command-line arguments, environment variables and logs.

| Field | Meaning |
| --- | --- |
| project_id | Positive integer project ID verified independently by the supervisor |
| repository | Exact path with namespace, for example `example/team/project` |
| base | Target branch, for example `main` or `release/stable` |
| revision | Approved current commit on the target branch |
| tree | Approved tree used in the source branch name |
| commit | Approved source commit with revision as its only parent |
| bearer | Short-lived project credential with read API access |

Object IDs must be lowercase, nonzero, 40-digit hexadecimal values. Path components accept ASCII letters, digits, hyphens, underscores and dots with conservative length and punctuation checks. Run `renovo stage-check BASE TREE COMMIT` in the trusted local repository before invoking the inspector. It verifies the branch, tree and parent against the approved local commit. The GitLab [Commits API](https://docs.gitlab.com/api/commits/) and branch API report the commit and its parents without a documented root tree ID. The observer uses the tree in the branch name and compares the full approved commit ID. It cannot verify a remote Git tree independently.

## Observation

1. Resolve the [project](https://docs.gitlab.com/api/projects/) by the encoded path and compare both the returned path and numeric ID to the approval. Use the approved numeric ID for subsequent requests.
2. List [merge requests](https://docs.gitlab.com/api/merge_requests/) in all states for the source branch `renovo/{revision}/{tree}` and target branch, with a two-row limit. Accept either no result or one open result with matching project, source and target project IDs, branches and source SHA. Hold ambiguous, closed, merged, stale and forked results.
3. Check both [branches](https://docs.gitlab.com/api/branches/) even for an empty list. Require exact branch names and tips and the single approved parent on the source commit.

Success returns only `head`, `base` and `merge_request`. The last value is either null or an object with a positive `iid` and a Boolean `draft`. Missing branches, invalid payloads, transport errors and mismatches return an error. Treat every failure as a hold. These reads are sequential, so the result is a point-in-time observation and grants no write authority.

The adapter uses HTTPS GET requests to the GitLab.com projects API only. Redirects are disabled. The [bearer header](https://docs.gitlab.com/api/rest/authentication/) goes through the transport's private stdin. The adapter has no endpoint override and performs no remote mutation. Tests in `src/gitlab.rs` simulate API responses without contacting GitLab. Live project access and private deployment support require separate validation.
