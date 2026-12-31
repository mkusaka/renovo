# Original ESLint mixed pin branch: observed checkout tag

This separate replay is not a replacement for the earlier all-synthetic
six-case source fixture. The official public `actions/checkout` tag
`v1` was resolved read-only on 2026-12-31 21:03 UTC to the exact commit
`50fbc622fc4ef5163becd7fab6573eac35f8462e`; reading that commit by SHA
returned the same identity. The observation is preserved in the fixed
[metadata fixture](../fixtures/original-complete-tree-source/eslint-checkout-v1-observation.reference.json)
SHA-256 `80cfff7c59ab9f9a03d940947631d058b757d77ef3f5ee6b7593772f3241d7a8`.
This identifies the tag resolution observation, not a signed archive,
validated workflow runtime or permission to execute/publish.

The separate pinned source replay replaces only the checkout v1
current-only entry's digest in the existing finite ESLint catalog.
All other catalog identities and timestamp choices remain synthetic.
The independently expected source output changes exactly the five
known digest occurrences and the dependent workflow output hashes;
all other source bytes are retained.

Actual fixed upstream replay and exact native
`564ceb06a091698babc45e11bf7a9c188dc6247d1dc0bacab87daa5f76da1a04`
returned zero candidate/literal differences for the original ESLint
current-only scenario: three branches, 13 steps, three changed file
instances, 12 literal edits and one separately held maintenance worker.
The full source literal result SHA-256 was
`c02253dd4f6a534f665f53e6f2e5d3b2ecb917f3f78a274b8b99518dc44ae75a`,
including candidate workflow content SHA-256
`c74977821d1628084623e60415bf771bd3cb8b7ec78b1ed6b0d863831f38d640`.
The source retains the existing mixed `renovate/pin-dependencies`
branch with nine root npm pins and the observed checkout digest.

Reproduce using `scripts/original_eslint_checkout_tag_reference.py`
with the existing pinned upstream, tree, public corpus, supplied source
and native binary arguments. This was an actual disposable source
literal comparison, with no package install, registry access, workflow
execution or remote operation during the comparator. The separate
original Yarn root graph projection and no-op standalone dedupe evidence
do not verify the full mixed branch's installed artifacts. Local mixed
branch transaction, full post-update runtime/archive evidence and
publication authorization remain open.
