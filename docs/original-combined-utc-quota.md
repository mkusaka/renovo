# Combined ordinary UTC-hour and branch capacity composition

Fixed source/native verification passed; no production behavior change.
Earlier common-current exact ordinary source Group/PR identities are
retained while all_ready/mixed_age known Groups expand. Unlike the prior
common expansion using precomputed hourly counts and 1/2 existing
branches, this comparison combines exact UTC event readback, observed
source branch ledgers with 9/10 existing Pi branches, and the existing
common-current open PR. This exercises existing branch without PR,
branch quota for absent branches, ordinary hourly count at the exact
calendar boundary, and no count consumption for pending or quota holds.

Independent pure fixed source helpers prepared: 10 UTC-hour cases and 6
ordinary branch-capacity snapshots / 112 planned source rows. Native
30 snapshots of combined ordinary source intent / 510 decisions:
121 create, 95 pending hold, 254 quota hold, 30 unchanged and 10 update.
The observed UTC event input and independently precomputed legacy count
must produce identical non-usage output; the native count is compared
against exact boundary/duplicate event observations. Direct ordinary
Pi test isolates eight compound states (9/10 existing branches, one or
two in-hour events, all-ready/mixed-age) with 144 decisions.
No actual provider/SCM/PR/worker operation, no authority or pending-check
override, no unknown source Group inference. Existing source roster,
priority, quota, and legacy behavior unchanged. Actual fixed pure source comparison passed UTC 10/10 and ordinary
capacity 6/6 snapshots/112 planned roster rows (exit 0). Official stable
1.101.0 jobs1 ordinary complete-tree suite passed 56/56 (21 slow, zero
skips; run 4c2ec66a-5f00-419b-b529-62f83a6aaf9c); strict lib/bin/test
Clippy and debug build passed. Independent native 30/30 combined
snapshots / 510 decision rows exactly matched all expected counts;
128 branch-limit status rows and 10 existing-branch no-PR create
intents. Every one of 30 native UTC readbacks had identical non-usage
wire output to the independent precomputed legacy count. External
operations=0.

Actual debug SHA256
50f3ea753e41a92a547b8856c36774b96252c5022cf518e8b2fcb57439105102
and reversible gzip SHA256
d53cb33d9beb0990ebf845087178888b2c9591851531ff41d11dd15681e9b68f
(14,752,905 bytes). Byte-identical to the prior verified production-
unchanged build. Decompression SHA256 and cmp identical, only own
stopped compiler target normally cleaned (656.6 MiB).
