#![forbid(unsafe_code)]
use renovo::snapshot::{Input, LockedInput, MAX, PublicInput, decode as snapshot};
use renovo::{isolation, planner, providers};
use serde::Deserialize;
use std::{
    io::{self, Read},
    process::ExitCode,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reconciliation {
    desired: Vec<renovo::Group>,
    open: Vec<renovo::reconcile::PullRequest>,
    complete: bool,
}

// Clearing a child's environment does not close a launcher socket. Check
// after argument validation, before touching input, ledgers or Podman.
#[cfg(target_os = "linux")]
fn check_sandbox_launcher() -> Result<(), &'static str> {
    isolation::paired::require_private_descriptors().map_err(|_| "sandbox launcher rejected")
}

#[cfg(target_os = "linux")]
fn supervised(command: &str, path: &std::path::Path) -> Result<(), String> {
    use renovo::sandbox::inspection::{Ledger, Observation, State};
    let ledger = Ledger::open(path).map_err(|_| "launch ledger unavailable")?;
    if command == "sandbox-status" {
        let mut counts = [0_usize; 5];
        for observation in ledger.inspect().map_err(|_| "inspection failed")?.values() {
            let bucket = match observation {
                Observation::Absent => 0,
                Observation::Present { state, .. } => match state {
                    State::Running => 1,
                    State::Paused => 2,
                    State::Exited => 3,
                    State::OtherPresent => 4,
                },
            };
            counts[bucket] += 1;
        }
        let [absent, running, paused, exited, other] = counts;
        return output(&serde_json::json!({
            "schema": 1, "absent": absent, "running": running, "paused": paused,
            "exited": exited, "other": other,
        }));
    }
    let mut input = zeroize::Zeroizing::new(Vec::new());
    io::stdin()
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut input)
        .map_err(|_| "artifact input failed")?;
    if input.len() > 16 * 1024 * 1024 {
        return Err("oversized artifact batch".into());
    }
    output(&renovo::dispatch::tracked_artifacts(&input, &ledger)?)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let command = args.first().and_then(|v| v.to_str());
    if args.len() == 1 {
        let text = match command {
            Some("--help" | "-h") => Some(include_str!("help.txt")),
            Some("--version" | "-V") => Some(concat!("renovo ", env!("CARGO_PKG_VERSION"), "\n")),
            _ => None,
        };
        if let Some(text) = text {
            use std::io::Write;
            return io::stdout()
                .lock()
                .write_all(text.as_bytes())
                .map_err(|_| "output failed".into());
        }
    }
    #[cfg(target_os = "linux")]
    if command == Some("private-artifacts") {
        let error = "private artifact batch failed";
        if args.len() == 2 && args[1] == "--check-scopes" {
            let report =
                isolation::scoped::local::check_scopes(io::stdin().lock()).map_err(|_| error)?;
            return output(&report);
        }
        if args.len() == 2 && args[1] == "--stats" {
            let report = isolation::scoped::local::private_artifacts_report(io::stdin().lock());
            output(&report)?;
            return report.success().then_some(()).ok_or_else(|| error.into());
        }
        if args.len() != 1 {
            return Err(error.into());
        }
        let report =
            isolation::scoped::local::private_artifacts(io::stdin().lock()).map_err(|_| error)?;
        return output(&report);
    }
    #[cfg(target_os = "linux")]
    if let Some(mode @ ("tracked-artifacts" | "sandbox-status")) = command {
        if args.len() != 2 {
            return Err("expected a launch directory".into());
        }
        check_sandbox_launcher()?;
        return supervised(mode, std::path::Path::new(&args[1]));
    }
    if command == Some("verify-elm-application") && args.len() == 1 {
        let error = "invalid or inconsistent reviewed Elm application graph";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::providers::elm::graph::review(request).map_err(|_| error)?);
    }
    if command == Some("preview-unity-editor-pair") && args.len() == 1 {
        let error = "invalid or unsupported paired Unity editor preview";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::providers::unity_editor::review(request).map_err(|_| error)?);
    }
    if command == Some("inspect-typst-coerced") && args.len() == 1 {
        let error = "invalid reviewed Typst package metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &renovo::registry::typst_coerced_review::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-gitlab-component") && args.len() == 1 {
        let error = "invalid reviewed GitLab component metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &renovo::registry::gitlab_component_review::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-eks-addon-scope") && args.len() == 1 {
        let error = "invalid reviewed EKS addon metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::registry::eks_addon_review::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-conan-registry") && args.len() == 1 {
        let error = "invalid reviewed Conan registry metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::registry::conan_review::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-go-module-directive") && args.len() == 1 {
        let error = "invalid reviewed Go directive metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &renovo::registry::go_directive_review::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-rust-toolchain-channel") && args.len() == 1 {
        let error = "invalid reviewed Rust toolchain channel metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &renovo::registry::rust_toolchain_review::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-hackage-pvp") && args.len() == 1 {
        let error = "invalid reviewed Hackage PVP metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::registry::pvp_review::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-julia-general-metadata") && args.len() == 1 {
        let error = "invalid reviewed Julia General metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::registry::julia_review::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-maven-coordinate-metadata") && args.len() == 1 {
        let error = "invalid reviewed Maven metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::registry::maven_review::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-gradle-version-metadata") && args.len() == 1 {
        let error = "invalid reviewed Gradle metadata";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&renovo::registry::gradle_review::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-pip-hashes") && args.len() == 1 {
        return output(&renovo::lockfile::pip::inspect(io::stdin().lock())?);
    }
    if command == Some("inspect-pip-hash-set") && args.len() == 1 {
        return output(&renovo::lockfile::pip::hash_set::inspect(
            io::stdin().lock(),
        )?);
    }
    if command == Some("verify-cargo-graph") && args.len() == 1 {
        return output(&renovo::lockfile::cargo::graph::read_report(
            io::stdin().lock(),
        )?);
    }
    if command == Some("inspect-best-practices-metadata-stage") && args.len() == 1 {
        let error = "invalid or unsupported original metadata stage inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::metadata_stage::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-peer-engine-stage") && args.len() == 1 {
        let error =
            "invalid or unsupported original wildcard peer and Node engine stage inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::inspect_peer_engine_stage(request)
                .map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-package-manager-stage") && args.len() == 1 {
        let error = "invalid or unsupported original Pi packageManager stage inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::inspect_package_manager_stage(request)
                .map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-action-stage") && args.len() == 1 {
        let error = "invalid or unsupported original action stage inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::action_stage::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-replacement-stage") && args.len() == 1 {
        let error = "invalid or unsupported replacement stage inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::replacement_stage::inspect(request)
                .map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-maintenance-branch") && args.len() == 1 {
        let error = "invalid or unsupported maintenance branch inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::maintenance_branch::inspect(request)
                .map_err(|_| error)?,
        );
    }
    if command == Some("verify-original-eslint-historical-range") && args.len() == 1 {
        let error = "invalid original historical ESLint range graph component request";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::original_historical_range::verify(request)?,
        );
    }
    if let Some(
        mode @ ("verify-original-eslint-historical-tree-range"
        | "branch-original-eslint-historical-tree-range"
        | "stage-check-original-eslint-historical-tree-range"
        | "withdraw-original-eslint-historical-tree-range"
        | "restore-original-eslint-historical-tree-range"),
    ) = command
    {
        use planner::operations::composite::original_historical_range as historical;
        let error = "invalid original historical ESLint local tree range component request";
        let wanted = match mode {
            "verify-original-eslint-historical-tree-range" => 1,
            "branch-original-eslint-historical-tree-range" => 2,
            _ => 4,
        };
        if args.len() != wanted {
            return Err(error.into());
        }
        let request = snapshot(io::stdin().lock(), error)?;
        if mode == "verify-original-eslint-historical-tree-range" {
            return output(&historical::verify_local(request)?);
        }
        let expected = args[1].to_str().ok_or(error)?;
        if mode == "branch-original-eslint-historical-tree-range" {
            return output(&historical::branch_local(request, expected)?);
        }
        let tree = args[2].to_str().ok_or(error)?;
        let commit = args[3].to_str().ok_or(error)?;
        return if mode == "stage-check-original-eslint-historical-tree-range" {
            output(&historical::stage_check_local(
                request, expected, tree, commit,
            )?)
        } else {
            output(&historical::move_local(
                request,
                expected,
                tree,
                commit,
                mode == "restore-original-eslint-historical-tree-range",
            )?)
        };
    }
    if let Some(mode @ ("verify" | "branch" | "stage-check" | "withdraw" | "restore")) =
        command.and_then(|c| c.strip_suffix("-original-pi-node24"))
    {
        use planner::operations::composite::original_pi_node24 as node;
        let error = "invalid original Pi node version component request";
        let wanted = match mode {
            "verify" => 1,
            "branch" => 2,
            _ => 4,
        };
        if args.len() != wanted {
            return Err(error.into());
        }
        let request = snapshot(io::stdin().lock(), error)?;
        if mode == "verify" {
            return output(&node::verify(request)?);
        }
        let expected = args[1].to_str().ok_or(error)?;
        if mode == "branch" {
            return output(&node::branch(request, expected)?);
        }
        let tree = args[2].to_str().ok_or(error)?;
        let commit = args[3].to_str().ok_or(error)?;
        return if mode == "stage-check" {
            output(&node::stage_check(request, expected, tree, commit)?)
        } else {
            output(&node::move_reviewed(
                request,
                expected,
                tree,
                commit,
                mode == "restore",
            )?)
        };
    }
    if let Some(
        mode @ ("verify-original-tree-pins"
        | "branch-original-tree-pins"
        | "stage-check-original-tree-pins"
        | "withdraw-original-tree-pins"
        | "restore-original-tree-pins"),
    ) = command
    {
        use planner::operations::composite::original_tree_pins as pins;
        let error = "invalid original exact source-tree pin request";
        let wanted = match mode {
            "verify-original-tree-pins" => 1,
            "branch-original-tree-pins" => 2,
            _ => 4,
        };
        if args.len() != wanted {
            return Err(error.into());
        }
        let request = snapshot(io::stdin().lock(), error)?;
        if mode == "verify-original-tree-pins" {
            return output(&pins::verify(request)?);
        }
        let expected = args[1].to_str().ok_or(error)?;
        if mode == "branch-original-tree-pins" {
            return output(&pins::branch(request, expected)?);
        }
        let tree = args[2].to_str().ok_or(error)?;
        let commit = args[3].to_str().ok_or(error)?;
        return if mode == "stage-check-original-tree-pins" {
            output(&pins::stage_check(request, expected, tree, commit)?)
        } else {
            output(&pins::move_reviewed(
                request,
                expected,
                tree,
                commit,
                mode == "restore-original-tree-pins",
            )?)
        };
    }
    if let Some(
        mode @ ("verify-original-eslint-tree-pins"
        | "branch-original-eslint-tree-pins"
        | "stage-check-original-eslint-tree-pins"
        | "withdraw-original-eslint-tree-pins"
        | "restore-original-eslint-tree-pins"),
    ) = command
    {
        use planner::operations::composite::original_tree_pins as pins;
        let error = "invalid original exact ESLint source-tree pin component request";
        let wanted = match mode {
            "verify-original-eslint-tree-pins" => 1,
            "branch-original-eslint-tree-pins" => 2,
            _ => 4,
        };
        if args.len() != wanted {
            return Err(error.into());
        }
        let request = snapshot(io::stdin().lock(), error)?;
        if mode == "verify-original-eslint-tree-pins" {
            return output(&pins::verify_eslint(request)?);
        }
        let expected = args[1].to_str().ok_or(error)?;
        if mode == "branch-original-eslint-tree-pins" {
            return output(&pins::branch_eslint(request, expected)?);
        }
        let tree = args[2].to_str().ok_or(error)?;
        let commit = args[3].to_str().ok_or(error)?;
        return if mode == "stage-check-original-eslint-tree-pins" {
            output(&pins::stage_check_eslint(request, expected, tree, commit)?)
        } else {
            output(&pins::move_reviewed_eslint(
                request,
                expected,
                tree,
                commit,
                mode == "restore-original-eslint-tree-pins",
            )?)
        };
    }
    if let Some(
        mode @ ("verify-original-eslint-mixed-tree-pins"
        | "branch-original-eslint-mixed-tree-pins"
        | "stage-check-original-eslint-mixed-tree-pins"
        | "withdraw-original-eslint-mixed-tree-pins"
        | "restore-original-eslint-mixed-tree-pins"),
    ) = command
    {
        use planner::operations::composite::original_tree_pins as pins;
        let error = "invalid original exact ESLint mixed source-tree pin component request";
        let wanted = match mode {
            "verify-original-eslint-mixed-tree-pins" => 1,
            "branch-original-eslint-mixed-tree-pins" => 2,
            _ => 4,
        };
        if args.len() != wanted {
            return Err(error.into());
        }
        let request = snapshot(io::stdin().lock(), error)?;
        if mode == "verify-original-eslint-mixed-tree-pins" {
            return output(&pins::verify_eslint_mixed(request)?);
        }
        let expected = args[1].to_str().ok_or(error)?;
        if mode == "branch-original-eslint-mixed-tree-pins" {
            return output(&pins::branch_eslint_mixed(request, expected)?);
        }
        let tree = args[2].to_str().ok_or(error)?;
        let commit = args[3].to_str().ok_or(error)?;
        return if mode == "stage-check-original-eslint-mixed-tree-pins" {
            output(&pins::stage_check_eslint_mixed(
                request, expected, tree, commit,
            )?)
        } else {
            output(&pins::move_reviewed_eslint_mixed(
                request,
                expected,
                tree,
                commit,
                mode == "restore-original-eslint-mixed-tree-pins",
            )?)
        };
    }
    if command == Some("inspect-original-whole-lifecycle") && args.len() == 1 {
        let error = "invalid exact original whole lifecycle controller request";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::original_whole_lifecycle::inspect(request)?,
        );
    }
    if command == Some("inspect-best-practices-original-complete-tree-literals") && args.len() == 1
    {
        let error = "invalid or unsupported original complete-tree literal artifact review";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::composite::complete_tree_artifact::inspect(request)?);
    }
    if command == Some("inspect-best-practices-original-complete-tree-candidates")
        && args.len() == 1
    {
        let error = "invalid or unsupported original complete-tree candidate review";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::composite::complete_tree_candidate::inspect(request)?);
    }
    if command == Some("inspect-best-practices-original-complete-tree") && args.len() == 1 {
        let error = "invalid or unsupported original complete-tree extraction";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::composite::complete_tree_source::inspect(request)?);
    }
    if command == Some("inspect-best-practices-original-source-joint") && args.len() == 1 {
        let error = "invalid or unsupported original source joint review";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::composite::joint_source::inspect(
            request,
        )?);
    }
    if command == Some("inspect-best-practices-original-npm-branch-stage") && args.len() == 1 {
        let error = "invalid or unsupported original ordinary npm branch stage";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::ordinary_source_branch::inspect(request)
                .map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-raw-pin-stage") && args.len() == 1 {
        let error = "invalid or unsupported raw pin stage inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::composite::raw_pin::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-composite") && args.len() == 1 {
        let error = "invalid or unsupported composite policy inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::composite::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-best-practices-post-update") && args.len() == 1 {
        let error = "invalid or unsupported post-update inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::post_update::inspect(request).map_err(|_| error)?);
    }
    if command == Some("preview-best-practices-replacement-manifest") && args.len() == 1 {
        let error = "invalid or unsupported npm replacement manifest preview";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::replacements::preview(request).map_err(|_| error)?);
    }
    if command == Some("inspect-best-practices-abandonment") && args.len() == 1 {
        let error = "invalid or unsupported abandonment inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::abandonment::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-best-practices-replacements") && args.len() == 1 {
        let error = "invalid or unsupported npm replacement inspection";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::replacements::inspect(request).map_err(|_| error)?);
    }
    if command == Some("preview-best-practices-commit-table") && args.len() == 1 {
        let error = "invalid or unsupported commit table preview";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::commit_table::preview(request).map_err(|_| error)?);
    }
    if command == Some("inspect-best-practices-candidate-groups") && args.len() == 1 {
        let error = "invalid or unsupported npm candidate grouping";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(
            &planner::operations::candidate_groups::inspect(request).map_err(|_| error)?,
        );
    }
    if command == Some("inspect-best-practices-candidates") && args.len() == 1 {
        let error = "invalid or unsupported npm candidate policy";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::candidates::inspect(request).map_err(|_| error)?);
    }
    if command == Some("inspect-best-practices-ranges")
        && args.len() == 2
        && args[1] == "--manifest"
    {
        let error = "invalid or unsupported npm manifest policy";
        let request = snapshot(io::stdin().lock(), error)?;
        return output(&planner::operations::ranges::inspect_manifest(request).map_err(|_| error)?);
    }
    let npm_checks = command == Some("inspect-best-practices-ages")
        && args.len() == 2
        && args[1] == "--npm-checks";
    let pr_limits =
        command == Some("inspect-best-practices") && args.len() == 2 && args[1] == "--pr-limits";
    if pr_limits
        || npm_checks
        || (matches!(
            command,
            Some(
                "inspect-best-practices"
                    | "inspect-best-practices-ages"
                    | "inspect-best-practices-groups"
                    | "inspect-best-practices-ranges"
            )
        ) && args.len() == 1)
    {
        let mut policy = String::new();
        let error = "invalid or unsupported best practices configuration";
        io::stdin()
            .lock()
            .take(1_048_577)
            .read_to_string(&mut policy)
            .map_err(|_| error)?;
        if policy.len() > 1_048_576 {
            return Err(error.into());
        }
        if pr_limits {
            return output(&planner::operations::limits::inspect(&policy).map_err(|_| error)?);
        }
        if npm_checks {
            return output(
                &planner::operations::age::inspect_npm_checks(&policy).map_err(|_| error)?,
            );
        }
        if command == Some("inspect-best-practices-ranges") {
            return output(&planner::operations::ranges::inspect(&policy).map_err(|_| error)?);
        }
        if command == Some("inspect-best-practices-groups") {
            return output(&planner::operations::groups::inspect(&policy).map_err(|_| error)?);
        }
        if command == Some("inspect-best-practices-ages") {
            return output(&planner::operations::age::inspect(&policy).map_err(|_| error)?);
        }
        return output(&planner::operations::assess(&policy).map_err(|_| error)?);
    }
    if command == Some("inspect-npm-lock") && args.len() == 1 {
        let request = snapshot(io::stdin().lock(), "invalid npm lock inspection")?;
        return output(&planner::npm_lock::inspect(request)?);
    }
    if command == Some("verify-npm-graph") && args.len() == 1 {
        return output(&renovo::lockfile::npm::read_report(io::stdin().lock())?);
    }
    if command == Some("inspect-docker-order") && args.len() == 1 {
        return output(&planner::docker_order::inspect(io::stdin().lock())?);
    }
    if command == Some("review-uv-leaf-lock-pair") && args.len() == 1 {
        return output(&renovo::lockfile::uv::local_pair::review(
            io::stdin().lock(),
        )?);
    }
    if command == Some("review-uv-https-leaf-lock-pair") && args.len() == 1 {
        return output(&renovo::lockfile::uv::https_pair::review(
            io::stdin().lock(),
        )?);
    }
    if command == Some("inspect-uv-leaf-lock") && args.len() == 1 {
        return output(&renovo::lockfile::uv::inspect(io::stdin().lock())?);
    }
    if command == Some("review-helm-chart-lock-pair") && args.len() == 1 {
        return output(&renovo::lockfile::helm::pair::review(io::stdin().lock())?);
    }
    if command == Some("inspect-helm-chart-lock") && args.len() == 1 {
        return output(&renovo::lockfile::helm::inspect(io::stdin().lock())?);
    }
    if command == Some("inspect-go-sums") && args.len() == 1 {
        return output(&renovo::lockfile::go_sums::read_report(io::stdin().lock())?);
    }
    if command == Some("verify-bundler-graph") && args.len() == 1 {
        return output(&renovo::lockfile::bundler::graph::read_report(
            io::stdin().lock(),
        )?);
    }
    if command == Some("verify-bun-graph") && args.len() == 1 {
        return output(&renovo::lockfile::bun::read_report(io::stdin().lock())?);
    }
    if matches!(
        command,
        Some("branch-yarn-dev-pins" | "branch-pnpm-dev-pins" | "branch-npm-dev-pins")
    ) && (args.len() == 3 || (args.len() == 4 && args[3] == "--selected"))
    {
        let selected = args.len() == 4;
        let base = args[1].to_str().ok_or("invalid base revision")?;
        let digest = args[2].to_str().ok_or("invalid review digest")?;
        let input = io::stdin().lock();
        let branch = match command {
            Some("branch-yarn-dev-pins") => {
                renovo::lockfile::yarn::pins::review_branch(input, base, digest, selected)
            }
            Some("branch-pnpm-dev-pins") => {
                renovo::lockfile::pnpm::pins::review_branch(input, base, digest, selected)
            }
            _ => renovo::lockfile::npm::pins::review_branch(input, base, digest, selected),
        };
        return output(&branch?);
    }
    if matches!(
        command,
        Some("verify-yarn-dev-pins" | "verify-pnpm-dev-pins" | "verify-npm-dev-pins")
    ) && (args.len() == 3 || (args.len() == 4 && args[3] == "--selected"))
        && args[1] == "--head"
    {
        let selected = args.len() == 4;
        let base = args[2].to_str().ok_or("invalid base revision")?;
        if command == Some("verify-npm-dev-pins") {
            return output(&renovo::lockfile::npm::pins::verify_committed(
                io::stdin().lock(),
                base,
                selected,
            )?);
        }
        if command == Some("verify-yarn-dev-pins") {
            return output(&renovo::lockfile::yarn::pins::verify_committed(
                io::stdin().lock(),
                base,
                selected,
            )?);
        }
        return output(&renovo::lockfile::pnpm::pins::verify_committed(
            io::stdin().lock(),
            base,
            selected,
        )?);
    }
    if matches!(
        command,
        Some("verify-yarn-dev-pins" | "verify-pnpm-dev-pins" | "verify-npm-dev-pins")
    ) && (args.len() == 1 || (args.len() == 2 && args[1] == "--selected"))
    {
        let selected = args.len() == 2;
        if command == Some("verify-npm-dev-pins") {
            return output(&renovo::lockfile::npm::pins::verify_candidate(
                io::stdin().lock(),
                selected,
            )?);
        }
        if command == Some("verify-yarn-dev-pins") {
            return output(&renovo::lockfile::yarn::pins::verify_candidate(
                io::stdin().lock(),
                selected,
            )?);
        }
        return output(&renovo::lockfile::pnpm::pins::verify_candidate(
            io::stdin().lock(),
            selected,
        )?);
    }
    if command == Some("preview-npm-dev-pins") && args.len() == 2 && args[1] == "--selected" {
        return output(&renovo::lockfile::npm::pins::preview_selected(
            io::stdin().lock(),
        )?);
    }
    if command == Some("preview-npm-dev-pins") && args.len() == 2 && args[1] == "--policy" {
        return output(&renovo::lockfile::npm::pins::preview_with_policy(
            io::stdin().lock(),
        )?);
    }
    if command == Some("preview-npm-dev-pins") && args.len() == 1 {
        return output(&renovo::lockfile::npm::pins::preview(io::stdin().lock())?);
    }
    if command == Some("preview-pnpm-dev-pins") && args.len() == 2 && args[1] == "--selected" {
        return output(&renovo::lockfile::pnpm::pins::preview_selected(
            io::stdin().lock(),
        )?);
    }
    if command == Some("preview-pnpm-dev-pins") && args.len() == 2 && args[1] == "--policy" {
        return output(&renovo::lockfile::pnpm::pins::preview_with_policy(
            io::stdin().lock(),
        )?);
    }
    if command == Some("preview-pnpm-dev-pins") && args.len() == 1 {
        return output(&renovo::lockfile::pnpm::pins::preview(io::stdin().lock())?);
    }
    if command == Some("preview-yarn-dev-pins") && args.len() == 2 && args[1] == "--selected" {
        return output(&renovo::lockfile::yarn::pins::preview_selected(
            io::stdin().lock(),
        )?);
    }
    if command == Some("preview-yarn-dev-pins") && args.len() == 2 && args[1] == "--policy" {
        return output(&renovo::lockfile::yarn::pins::preview_with_policy(
            io::stdin().lock(),
        )?);
    }
    if command == Some("preview-yarn-dev-pins") && args.len() == 1 {
        return output(&renovo::lockfile::yarn::pins::preview(io::stdin().lock())?);
    }
    if (matches!(
        command,
        Some("verify-helm-https-chart-lock-pair" | "branch-helm-https-chart-lock-pair")
    ) && args.len() == 2)
        || (matches!(
            command,
            Some("stage-check-helm-https-chart-lock-pair" | "restore-helm-https-chart-lock-pair")
        ) && args.len() == 4)
    {
        let arg = |i: usize| args[i].to_str().ok_or("invalid revision");
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        const LIMIT: usize = 16 * 1024 * 1024;
        io::stdin()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "transaction input failed")?;
        if bytes.len() > LIMIT {
            return Err("oversized transaction".into());
        }
        let base = arg(1)?;
        return match command {
            Some("verify-helm-https-chart-lock-pair") => {
                output(&renovo::lockfile::helm::pair::verify_local(&bytes, base)?)
            }
            Some("branch-helm-https-chart-lock-pair") => {
                output(&renovo::lockfile::helm::pair::branch_local(&bytes, base)?)
            }
            Some("stage-check-helm-https-chart-lock-pair") => output(
                &renovo::lockfile::helm::pair::stage_local(&bytes, base, arg(2)?, arg(3)?)?,
            ),
            Some("restore-helm-https-chart-lock-pair") => output(
                &renovo::lockfile::helm::pair::restore_local(&bytes, base, arg(2)?, arg(3)?)?,
            ),
            _ => Err("invalid command".into()),
        };
    }
    if (matches!(
        command,
        Some("verify-uv-https-leaf-lock-pair" | "branch-uv-https-leaf-lock-pair")
    ) && args.len() == 2)
        || (matches!(
            command,
            Some("stage-check-uv-https-leaf-lock-pair" | "restore-uv-https-leaf-lock-pair")
        ) && args.len() == 4)
    {
        let arg = |i: usize| args[i].to_str().ok_or("invalid revision");
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        const LIMIT: usize = 8 * 1024 * 1024;
        io::stdin()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "transaction input failed")?;
        if bytes.len() > LIMIT {
            return Err("oversized transaction".into());
        }
        let base = arg(1)?;
        return match command {
            Some("verify-uv-https-leaf-lock-pair") => output(
                &renovo::lockfile::uv::https_pair::verify_local(&bytes, base)?,
            ),
            Some("branch-uv-https-leaf-lock-pair") => output(
                &renovo::lockfile::uv::https_pair::branch_local(&bytes, base)?,
            ),
            Some("stage-check-uv-https-leaf-lock-pair") => output(
                &renovo::lockfile::uv::https_pair::stage_local(&bytes, base, arg(2)?, arg(3)?)?,
            ),
            Some("restore-uv-https-leaf-lock-pair") => output(
                &renovo::lockfile::uv::https_pair::restore_local(&bytes, base, arg(2)?, arg(3)?)?,
            ),
            _ => Err("invalid command".into()),
        };
    }
    if (command == Some("branch-yarn-dedupe-highest") && args.len() == 2)
        || (matches!(
            command,
            Some("stage-check-yarn-dedupe-highest" | "restore-yarn-dedupe-highest")
        ) && args.len() == 4)
    {
        let arg = |i: usize| args[i].to_str().ok_or("invalid revision");
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        const LIMIT: usize = 16 * 1024 * 1024;
        io::stdin()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "transaction input failed")?;
        if bytes.len() > LIMIT {
            return Err("oversized transaction".into());
        }
        let base = arg(1)?;
        return output(&match command {
            Some("branch-yarn-dedupe-highest") => {
                renovo::lockfile::yarn::dedupe::branch(&bytes, base)
            }
            Some("stage-check-yarn-dedupe-highest") => {
                renovo::lockfile::yarn::dedupe::stage_check(&bytes, base, arg(2)?, arg(3)?)
            }
            Some("restore-yarn-dedupe-highest") => {
                renovo::lockfile::yarn::dedupe::restore(&bytes, base, arg(2)?, arg(3)?)
            }
            _ => return Err("invalid command".into()),
        }?);
    }
    if command == Some("preview-yarn-dedupe-highest") && args.len() == 1 {
        return output(&renovo::lockfile::yarn::dedupe::preview(
            io::stdin().lock(),
        )?);
    }
    if command == Some("verify-yarn-graph") && args.len() == 1 {
        return output(&renovo::lockfile::yarn::read_report(io::stdin().lock())?);
    }
    if command == Some("review-docker-digest") && args.len() == 1 {
        return output(&providers::docker_digest::read_review(io::stdin().lock())?);
    }
    if matches!(
        command,
        Some("inspect-maintenance" | "inspect-maintenance-targets")
    ) && args.len() == 2
    {
        let now = args[1]
            .to_str()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or("expected a Unix timestamp")?;
        if command == Some("inspect-maintenance-targets") {
            return output(&planner::maintenance::inspect_targets(
                io::stdin().lock(),
                now,
            )?);
        }
        let mut config = String::new();
        io::stdin()
            .lock()
            .take(1024 * 1024 + 1)
            .read_to_string(&mut config)
            .map_err(|_| "invalid maintenance configuration")?;
        return output(&planner::maintenance::inspect(&config, now)?);
    }
    if command == Some("inspect-recommended-groups") && args.len() == 1 {
        return output(&planner::recommended::inspect(io::stdin().lock())?);
    }
    if command == Some("review-digest") && args.len() == 1 {
        return output(&planner::digest::read_review(io::stdin().lock())?);
    }
    let platforms = matches!(
        command,
        Some("verify-homebrew-platforms" | "branch-homebrew-platforms")
    );
    if (platforms
        || matches!(
            command,
            Some(
                "verify-npm-update"
                    | "verify-npm-lock-only"
                    | "branch-npm-lock-only"
                    | "branch-npm-update"
                    | "verify-gradle"
                    | "branch-gradle"
                    | "verify-pip-hashes"
                    | "verify-pip-hash-set"
                    | "branch-pip-hash-set"
                    | "branch-pip-hashes"
                    | "branch-cargo-update"
                    | "verify-cargo-lock-only"
                    | "verify-cargo-transitive-pair"
                    | "verify-cargo-topology-pair"
                    | "verify-cargo-grouped-pair"
                    | "verify-cargo-overlap-pair"
                    | "verify-cargo-split-pair"
                    | "branch-cargo-lock-only"
                    | "branch-cargo-transitive-pair"
                    | "branch-cargo-topology-pair"
                    | "branch-cargo-grouped-pair"
                    | "branch-cargo-overlap-pair"
                    | "branch-cargo-split-pair"
                    | "verify-cargo-update"
                    | "verify-bun"
                    | "branch-bun"
                    | "verify-bun-mirror"
                    | "branch-bun-mirror"
                    | "verify-yarn"
                    | "branch-yarn"
                    | "verify-pnpm"
                    | "verify-pnpm-workspace"
                    | "branch-pnpm-workspace"
                    | "verify-nuget-cpm-repository"
                    | "branch-nuget-cpm-repository"
                    | "verify-nuget-cpm-project-fanout"
                    | "branch-nuget-cpm-project-fanout"
                    | "verify-nuget-cpm-project-chain"
                    | "branch-nuget-cpm-project-chain"
                    | "verify-nuget-cpm-project-graph"
                    | "branch-nuget-cpm-project-graph"
                    | "verify-nuget-cpm-roster"
                    | "verify-nuget-cpm-package-graph"
                    | "verify-nuget-cpm-package-topology"
                    | "verify-nuget-cpm-grouped-package-topology"
                    | "verify-nuget-cpm-project-package-topology"
                    | "branch-nuget-cpm-roster"
                    | "branch-nuget-cpm-package-graph"
                    | "branch-nuget-cpm-package-topology"
                    | "branch-nuget-cpm-grouped-package-topology"
                    | "branch-nuget-cpm-project-package-topology"
                    | "verify-nuget-cpm-shared"
                    | "branch-nuget-cpm-shared"
                    | "verify-nuget-cpm"
                    | "branch-nuget-cpm"
                    | "verify-nuget-lock"
                    | "branch-nuget-lock"
                    | "verify-terraform-provider-lock"
                    | "branch-terraform-provider-lock"
                    | "verify-nuget-graph"
                    | "verify-nuget-package-topology"
                    | "verify-nuget-grouped-package-topology"
                    | "verify-nuget-static-package-topology"
                    | "branch-nuget-graph"
                    | "branch-nuget-package-topology"
                    | "branch-nuget-grouped-package-topology"
                    | "branch-nuget-static-package-topology"
                    | "verify-go-leaf-sums"
                    | "verify-go-mvs-sums"
                    | "verify-go-mvs-multilevel-sums"
                    | "verify-go-mvs-grouped-sums"
                    | "verify-go-mvs-fanout-sums"
                    | "branch-go-leaf-sums"
                    | "branch-go-mvs-sums"
                    | "branch-go-mvs-multilevel-sums"
                    | "branch-go-mvs-grouped-sums"
                    | "branch-go-mvs-fanout-sums"
                    | "verify-swift-lock"
                    | "branch-pnpm"
                    | "verify-workspace"
                    | "branch-workspace"
                    | "verify-homebrew"
                    | "branch-homebrew"
            )
        ))
        && args.len() == 3
    {
        let name = args[1].to_str().ok_or("invalid group")?;
        let base = args[2].to_str().ok_or("invalid revision")?;
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        let limit = if platforms {
            renovo::publish::PLATFORM_INPUT_LIMIT
        } else {
            16 * 1024 * 1024
        };
        io::stdin()
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "transaction input failed")?;
        if bytes.len() > limit {
            return Err("oversized transaction".into());
        }
        return match command {
            Some("verify-npm-lock-only") => output(&renovo::lockfile::npm::review_lock_only(
                &bytes, name, base,
            )?),
            Some("branch-npm-lock-only") => output(&renovo::lockfile::npm::branch_lock_only(
                &bytes, name, base,
            )?),
            Some("verify-npm-update" | "branch-npm-update") => {
                output(&renovo::publish::npm_update(
                    &bytes,
                    name,
                    base,
                    command == Some("branch-npm-update"),
                )?)
            }
            Some("verify-gradle" | "branch-gradle") => output(&renovo::publish::gradle(
                &bytes,
                name,
                base,
                command == Some("branch-gradle"),
            )?),
            Some("verify-pip-hash-set") => output(&renovo::lockfile::pip::hash_set::verify(
                &bytes, name, base,
            )?),
            Some("branch-pip-hash-set") => output(&renovo::lockfile::pip::hash_set::branch(
                &bytes, name, base,
            )?),
            Some("verify-pip-hashes" | "branch-pip-hashes") => {
                output(&renovo::publish::pip_hashes(
                    &bytes,
                    name,
                    base,
                    command == Some("branch-pip-hashes"),
                )?)
            }
            Some("verify-cargo-transitive-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::review(&bytes, name, base)?,
            ),
            Some("branch-cargo-transitive-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::branch(&bytes, name, base)?,
            ),
            Some("verify-cargo-topology-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::review_topology(
                    &bytes, name, base,
                )?,
            ),
            Some("branch-cargo-topology-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::branch_topology(
                    &bytes, name, base,
                )?,
            ),
            Some("verify-cargo-grouped-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::grouped::review(
                    &bytes, name, base,
                )?,
            ),
            Some("branch-cargo-grouped-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::grouped::branch(
                    &bytes, name, base,
                )?,
            ),
            Some("verify-cargo-overlap-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::grouped::review_overlap(
                    &bytes, name, base,
                )?,
            ),
            Some("branch-cargo-overlap-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::grouped::branch_overlap(
                    &bytes, name, base,
                )?,
            ),
            Some("verify-cargo-split-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::grouped::review_split(
                    &bytes, name, base,
                )?,
            ),
            Some("branch-cargo-split-pair") => output(
                &renovo::lockfile::cargo::graph::transitive_pair::grouped::branch_split(
                    &bytes, name, base,
                )?,
            ),
            Some("verify-cargo-lock-only") => output(
                &renovo::lockfile::cargo::graph::lock_only::review(&bytes, name, base)?,
            ),
            Some("branch-cargo-lock-only") => output(
                &renovo::lockfile::cargo::graph::lock_only::branch(&bytes, name, base)?,
            ),
            Some("branch-cargo-update") => {
                output(&renovo::publish::branch_cargo_update(&bytes, name, base)?)
            }
            Some("verify-cargo-update") => {
                output(&renovo::lockfile::cargo::graph::review(&bytes, name, base)?)
            }
            Some("verify-bun-mirror") => {
                output(&renovo::lockfile::bun::mirror::review(&bytes, name, base)?)
            }
            Some("branch-bun-mirror") => {
                output(&renovo::lockfile::bun::mirror::branch(&bytes, name, base)?)
            }
            Some("verify-bun" | "branch-bun") => output(&renovo::publish::bun(
                &bytes,
                name,
                base,
                command == Some("branch-bun"),
            )?),
            Some("verify-yarn" | "branch-yarn") => output(&renovo::publish::yarn(
                &bytes,
                name,
                base,
                command == Some("branch-yarn"),
            )?),
            Some("verify-pnpm-workspace") => {
                output(&renovo::publish::pnpm_workspace(&bytes, name, base)?)
            }
            Some("branch-pnpm-workspace") => {
                output(&renovo::publish::branch_pnpm_workspace(&bytes, name, base)?)
            }
            Some("verify-go-leaf-sums") => output(&renovo::lockfile::go_sums::leaf::verify(
                &bytes, name, base,
            )?),
            Some("verify-go-mvs-sums") => {
                output(&renovo::lockfile::go_sums::mvs::verify(&bytes, name, base)?)
            }
            Some("verify-go-mvs-multilevel-sums") => output(
                &renovo::lockfile::go_sums::mvs::multilevel::verify(&bytes, name, base)?,
            ),
            Some("verify-go-mvs-grouped-sums") => output(
                &renovo::lockfile::go_sums::mvs::grouped::verify(&bytes, name, base)?,
            ),
            Some("verify-go-mvs-fanout-sums") => output(
                &renovo::lockfile::go_sums::mvs::fanout::verify(&bytes, name, base)?,
            ),
            Some("branch-go-leaf-sums") => output(&renovo::lockfile::go_sums::leaf::branch(
                &bytes, name, base,
            )?),
            Some("branch-go-mvs-sums") => {
                output(&renovo::lockfile::go_sums::mvs::branch(&bytes, name, base)?)
            }
            Some("branch-go-mvs-multilevel-sums") => output(
                &renovo::lockfile::go_sums::mvs::multilevel::branch(&bytes, name, base)?,
            ),
            Some("branch-go-mvs-grouped-sums") => output(
                &renovo::lockfile::go_sums::mvs::grouped::branch(&bytes, name, base)?,
            ),
            Some("branch-go-mvs-fanout-sums") => output(
                &renovo::lockfile::go_sums::mvs::fanout::branch(&bytes, name, base)?,
            ),
            Some("verify-swift-lock") => {
                output(&renovo::lockfile::swift::verify(&bytes, name, base)?)
            }
            Some("verify-terraform-provider-lock") => {
                output(&renovo::lockfile::terraform::verify(&bytes, name, base)?)
            }
            Some("branch-terraform-provider-lock") => {
                output(&renovo::lockfile::terraform::branch(&bytes, name, base)?)
            }
            Some("verify-nuget-cpm-repository") => output(
                &renovo::lockfile::nuget::cpm::repository::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-repository") => output(
                &renovo::lockfile::nuget::cpm::repository::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-project-fanout") => output(
                &renovo::lockfile::nuget::cpm::project_fanout::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-project-fanout") => output(
                &renovo::lockfile::nuget::cpm::project_fanout::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-project-chain") => output(
                &renovo::lockfile::nuget::cpm::project_chain::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-project-chain") => output(
                &renovo::lockfile::nuget::cpm::project_chain::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-project-graph") => output(
                &renovo::lockfile::nuget::cpm::project_graph::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-project-graph") => output(
                &renovo::lockfile::nuget::cpm::project_graph::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-roster") => output(
                &renovo::lockfile::nuget::cpm::roster::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-roster") => output(
                &renovo::lockfile::nuget::cpm::roster::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-package-graph") => output(
                &renovo::lockfile::nuget::cpm::package_graph::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-package-graph") => output(
                &renovo::lockfile::nuget::cpm::package_graph::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-package-topology") => output(
                &renovo::lockfile::nuget::cpm::package_topology::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-package-topology") => output(
                &renovo::lockfile::nuget::cpm::package_topology::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm-grouped-package-topology") => output(
                &renovo::lockfile::nuget::cpm::grouped_package_topology::verify(
                    &bytes, name, base,
                )?,
            ),
            Some("branch-nuget-cpm-grouped-package-topology") => output(
                &renovo::lockfile::nuget::cpm::grouped_package_topology::branch(
                    &bytes, name, base,
                )?,
            ),
            Some("verify-nuget-cpm-project-package-topology") => output(
                &renovo::lockfile::nuget::cpm::project_package_topology::verify(
                    &bytes, name, base,
                )?,
            ),
            Some("branch-nuget-cpm-project-package-topology") => output(
                &renovo::lockfile::nuget::cpm::project_package_topology::branch(
                    &bytes, name, base,
                )?,
            ),
            Some("verify-nuget-cpm-shared") => output(
                &renovo::lockfile::nuget::cpm::shared::verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-cpm-shared") => output(
                &renovo::lockfile::nuget::cpm::shared::branch(&bytes, name, base)?,
            ),
            Some("verify-nuget-cpm") => {
                output(&renovo::lockfile::nuget::cpm::verify(&bytes, name, base)?)
            }
            Some("branch-nuget-cpm") => {
                output(&renovo::lockfile::nuget::cpm::branch(&bytes, name, base)?)
            }
            Some("verify-nuget-lock") => {
                output(&renovo::lockfile::nuget::verify(&bytes, name, base)?)
            }
            Some("branch-nuget-lock") => {
                output(&renovo::lockfile::nuget::branch(&bytes, name, base)?)
            }
            Some("verify-nuget-graph") => {
                output(&renovo::lockfile::nuget::graph::verify(&bytes, name, base)?)
            }
            Some("verify-nuget-package-topology") => output(
                &renovo::lockfile::nuget::graph::topology::verify(&bytes, name, base)?,
            ),
            Some("verify-nuget-grouped-package-topology") => output(
                &renovo::lockfile::nuget::graph::topology::group_verify(&bytes, name, base)?,
            ),
            Some("verify-nuget-static-package-topology") => output(
                &renovo::lockfile::nuget::graph::topology::static_verify(&bytes, name, base)?,
            ),
            Some("branch-nuget-graph") => {
                output(&renovo::lockfile::nuget::graph::branch(&bytes, name, base)?)
            }
            Some("branch-nuget-package-topology") => output(
                &renovo::lockfile::nuget::graph::topology::branch(&bytes, name, base)?,
            ),
            Some("branch-nuget-grouped-package-topology") => output(
                &renovo::lockfile::nuget::graph::topology::group_branch(&bytes, name, base)?,
            ),
            Some("branch-nuget-static-package-topology") => output(
                &renovo::lockfile::nuget::graph::topology::static_branch(&bytes, name, base)?,
            ),
            Some("verify-pnpm" | "branch-pnpm") => output(&renovo::publish::pnpm(
                &bytes,
                name,
                base,
                command == Some("branch-pnpm"),
            )?),
            Some("verify-homebrew-platforms" | "branch-homebrew-platforms") => {
                output(&renovo::publish::homebrew_platforms(
                    &bytes,
                    name,
                    base,
                    command == Some("branch-homebrew-platforms"),
                )?)
            }
            Some("verify-homebrew") => {
                output(renovo::publish::homebrew_proposal(&bytes, name, base)?.files())
            }
            Some("branch-homebrew") => {
                output(&renovo::publish::branch_homebrew(&bytes, name, base)?)
            }
            _ => output(&renovo::publish::workspace(
                &bytes,
                name,
                base,
                command == Some("branch-workspace"),
            )?),
        };
    }
    if command == Some("branch-gitlink") && args.len() == 2 {
        let base = args[1].to_str().ok_or("invalid revision")?;
        let mut bytes = Vec::new();
        io::stdin()
            .take(8193)
            .read_to_end(&mut bytes)
            .map_err(|_| "invalid approval")?;
        return output(&renovo::git::gitlink(base, &bytes)?);
    }
    #[cfg(target_os = "linux")]
    if command == Some("sandbox-check") && args.len() == 2 && args[1] == "--policy" {
        let checked = renovo::sandbox::check_deployment(io::stdin().lock())
            .map_err(|_| "sandbox policy check failed")?;
        return output(&serde_json::json!({"schema":1,"offline":true,"profiles_checked":checked}));
    }
    if command == Some("sandbox-check") && args.len() == 2 {
        #[cfg(target_os = "linux")]
        check_sandbox_launcher()?;
        renovo::sandbox::probe(args[1].to_str().ok_or("invalid image")?)
            .map_err(|_| "sandbox probe failed")?;
        return output(&serde_json::json!({"schema":1,"offline":true,"disposable_jobs":2}));
    }
    if command == Some("migrate-check") && args.len() == 3 {
        let path = args[1].to_str().ok_or("invalid config path")?;
        let base = args[2].to_str().ok_or("invalid revision")?;
        return output(&planner::migrate::check(path, base).map_err(|_| "migration check failed")?);
    }
    if command == Some("github-lifecycle-live") && args.len() == 1 {
        return output(&renovo::reconcile::lifecycle::github::collect(
            io::stdin().lock(),
        )?);
    }
    if command == Some("github-lifecycle") && args.len() == 1 {
        return output(&renovo::reconcile::lifecycle::github::inspect(
            io::stdin().lock(),
        )?);
    }
    if command == Some("github-scm") && args.len() == 1 {
        return output(&renovo::scm::github::status(io::stdin().lock())?);
    }
    if command == Some("migrate-branch") && args.len() == 3 {
        let path = args[1].to_str().ok_or("invalid config path")?;
        let base = args[2].to_str().ok_or("invalid revision")?;
        return output(
            &planner::migrate::create_branch(path, base).map_err(|_| "migration branch failed")?,
        );
    }
    if matches!(
        command,
        Some(
            "restore-nuget-cpm-repository"
                | "stage-check-nuget-cpm-repository"
                | "restore-nuget-cpm-project-fanout"
                | "stage-check-nuget-cpm-project-fanout"
                | "restore-nuget-cpm-project-chain"
                | "stage-check-nuget-cpm-project-chain"
                | "restore-nuget-cpm-project-graph"
                | "stage-check-nuget-cpm-project-graph"
                | "restore-nuget-cpm-roster"
                | "restore-nuget-cpm-package-graph"
                | "restore-nuget-cpm-package-topology"
                | "restore-nuget-cpm-grouped-package-topology"
                | "restore-nuget-cpm-project-package-topology"
                | "stage-check-nuget-cpm-roster"
                | "stage-check-nuget-cpm-package-graph"
                | "stage-check-nuget-cpm-package-topology"
                | "stage-check-nuget-cpm-grouped-package-topology"
                | "stage-check-nuget-cpm-project-package-topology"
                | "restore-nuget-cpm-shared"
                | "stage-check-nuget-cpm-shared"
                | "restore-nuget-cpm"
                | "stage-check-nuget-cpm"
                | "restore-nuget-lock"
                | "restore-nuget-graph"
                | "restore-nuget-package-topology"
                | "restore-nuget-grouped-package-topology"
                | "restore-nuget-static-package-topology"
                | "restore-go-leaf-sums"
                | "restore-go-mvs-sums"
                | "restore-go-mvs-multilevel-sums"
                | "restore-go-mvs-grouped-sums"
                | "restore-go-mvs-fanout-sums"
                | "stage-check-nuget-lock"
                | "stage-check-nuget-graph"
                | "stage-check-nuget-package-topology"
                | "stage-check-nuget-grouped-package-topology"
                | "stage-check-nuget-static-package-topology"
                | "stage-check-go-leaf-sums"
                | "stage-check-go-mvs-sums"
                | "stage-check-go-mvs-multilevel-sums"
                | "stage-check-go-mvs-grouped-sums"
                | "stage-check-go-mvs-fanout-sums"
                | "stage-check-pip-hashes"
                | "restore-pip-hashes"
                | "stage-check-pip-hash-set"
                | "restore-pip-hash-set"
                | "stage-check-terraform-provider-lock"
                | "restore-terraform-provider-lock"
                | "stage-check-pnpm-workspace"
                | "stage-check-npm-lock-only"
                | "stage-check-cargo-lock-only"
                | "stage-check-cargo-transitive-pair"
                | "stage-check-cargo-topology-pair"
                | "stage-check-cargo-grouped-pair"
                | "stage-check-cargo-overlap-pair"
                | "stage-check-cargo-split-pair"
                | "restore-cargo-lock-only"
                | "restore-cargo-transitive-pair"
                | "restore-cargo-topology-pair"
                | "restore-cargo-grouped-pair"
                | "restore-cargo-overlap-pair"
                | "restore-cargo-split-pair"
                | "stage-check-bun-mirror"
                | "restore-bun-mirror"
                | "restore-npm-lock-only"
                | "restore-pnpm-workspace"
                | "stage-check-gradle"
                | "restore-gradle"
        )
    ) && args.len() == 5
    {
        let name = args[1].to_str().ok_or("invalid group")?;
        let arg = |i: usize| args[i].to_str().ok_or("invalid revision");
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        const LIMIT: usize = 16 * 1024 * 1024;
        io::stdin()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "transaction input failed")?;
        if bytes.len() > LIMIT {
            return Err("oversized transaction".into());
        }
        let (base, tree, commit) = (arg(2)?, arg(3)?, arg(4)?);
        return output(&match command {
            Some("restore-nuget-cpm-repository") => {
                renovo::lockfile::nuget::cpm::repository::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-cpm-repository") => {
                renovo::lockfile::nuget::cpm::repository::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-project-fanout") => {
                renovo::lockfile::nuget::cpm::project_fanout::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-project-fanout") => {
                renovo::lockfile::nuget::cpm::project_fanout::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-project-chain") => {
                renovo::lockfile::nuget::cpm::project_chain::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-project-chain") => {
                renovo::lockfile::nuget::cpm::project_chain::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-project-graph") => {
                renovo::lockfile::nuget::cpm::project_graph::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-project-graph") => {
                renovo::lockfile::nuget::cpm::project_graph::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-roster") => {
                renovo::lockfile::nuget::cpm::roster::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-cpm-roster") => {
                renovo::lockfile::nuget::cpm::roster::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-nuget-cpm-package-graph") => {
                renovo::lockfile::nuget::cpm::package_graph::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-package-graph") => {
                renovo::lockfile::nuget::cpm::package_graph::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-package-topology") => {
                renovo::lockfile::nuget::cpm::package_topology::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-package-topology") => {
                renovo::lockfile::nuget::cpm::package_topology::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-grouped-package-topology") => {
                renovo::lockfile::nuget::cpm::grouped_package_topology::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-grouped-package-topology") => {
                renovo::lockfile::nuget::cpm::grouped_package_topology::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-project-package-topology") => {
                renovo::lockfile::nuget::cpm::project_package_topology::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-cpm-project-package-topology") => {
                renovo::lockfile::nuget::cpm::project_package_topology::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-cpm-shared") => {
                renovo::lockfile::nuget::cpm::shared::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-cpm-shared") => {
                renovo::lockfile::nuget::cpm::shared::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-nuget-cpm") => {
                renovo::lockfile::nuget::cpm::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-cpm") => {
                renovo::lockfile::nuget::cpm::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-nuget-lock") => {
                renovo::lockfile::nuget::restore(&bytes, name, base, tree, commit)
            }
            Some("restore-nuget-graph") => {
                renovo::lockfile::nuget::graph::restore(&bytes, name, base, tree, commit)
            }
            Some("restore-nuget-package-topology") => {
                renovo::lockfile::nuget::graph::topology::restore(&bytes, name, base, tree, commit)
            }
            Some("restore-nuget-grouped-package-topology") => {
                renovo::lockfile::nuget::graph::topology::group_restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-nuget-static-package-topology") => {
                renovo::lockfile::nuget::graph::topology::static_restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-go-leaf-sums") => {
                renovo::lockfile::go_sums::leaf::restore(&bytes, name, base, tree, commit)
            }
            Some("restore-go-mvs-sums") => {
                renovo::lockfile::go_sums::mvs::restore(&bytes, name, base, tree, commit)
            }
            Some("restore-go-mvs-multilevel-sums") => {
                renovo::lockfile::go_sums::mvs::multilevel::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-go-mvs-grouped-sums") => {
                renovo::lockfile::go_sums::mvs::grouped::restore(&bytes, name, base, tree, commit)
            }
            Some("restore-go-mvs-fanout-sums") => {
                renovo::lockfile::go_sums::mvs::fanout::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-lock") => {
                renovo::lockfile::nuget::stage_check(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-graph") => {
                renovo::lockfile::nuget::graph::stage_check(&bytes, name, base, tree, commit)
            }
            Some("stage-check-nuget-package-topology") => {
                renovo::lockfile::nuget::graph::topology::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-grouped-package-topology") => {
                renovo::lockfile::nuget::graph::topology::group_stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-nuget-static-package-topology") => {
                renovo::lockfile::nuget::graph::topology::static_stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-go-leaf-sums") => {
                renovo::lockfile::go_sums::leaf::stage_check(&bytes, name, base, tree, commit)
            }
            Some("stage-check-go-mvs-sums") => {
                renovo::lockfile::go_sums::mvs::stage_check(&bytes, name, base, tree, commit)
            }
            Some("stage-check-go-mvs-multilevel-sums") => {
                renovo::lockfile::go_sums::mvs::multilevel::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-go-mvs-grouped-sums") => {
                renovo::lockfile::go_sums::mvs::grouped::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-go-mvs-fanout-sums") => {
                renovo::lockfile::go_sums::mvs::fanout::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-pip-hashes") => {
                renovo::lockfile::pip::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-pip-hashes") => {
                renovo::lockfile::pip::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-pip-hash-set") => {
                renovo::lockfile::pip::hash_set::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-pip-hash-set") => {
                renovo::lockfile::pip::hash_set::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-terraform-provider-lock") => {
                renovo::lockfile::terraform::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-terraform-provider-lock") => {
                renovo::lockfile::terraform::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-bun-mirror") => {
                renovo::lockfile::bun::mirror::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-bun-mirror") => {
                renovo::lockfile::bun::mirror::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-cargo-transitive-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-cargo-transitive-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-cargo-topology-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::stage_check_topology(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-cargo-topology-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::restore_topology(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-cargo-grouped-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::grouped::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-cargo-grouped-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::grouped::restore(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-cargo-overlap-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::grouped::stage_check_overlap(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-cargo-overlap-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::grouped::restore_overlap(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-cargo-split-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::grouped::stage_check_split(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-cargo-split-pair") => {
                renovo::lockfile::cargo::graph::transitive_pair::grouped::restore_split(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("stage-check-cargo-lock-only") => {
                renovo::lockfile::cargo::graph::lock_only::stage_check(
                    &bytes, name, base, tree, commit,
                )
            }
            Some("restore-cargo-lock-only") => {
                renovo::lockfile::cargo::graph::lock_only::restore(&bytes, name, base, tree, commit)
            }
            Some("stage-check-npm-lock-only") => {
                renovo::lockfile::npm::stage_check_lock_only(&bytes, name, base, tree, commit)
            }
            Some("restore-npm-lock-only") => {
                renovo::lockfile::npm::restore_lock_only(&bytes, name, base, tree, commit)
            }
            Some("stage-check-pnpm-workspace") => {
                renovo::publish::stage_check_pnpm_workspace(&bytes, name, base, tree, commit)
            }
            Some("restore-pnpm-workspace") => {
                renovo::publish::restore_pnpm_workspace(&bytes, name, base, tree, commit)
            }
            Some("stage-check-gradle") => {
                renovo::lockfile::gradle::stage_check(&bytes, name, base, tree, commit)
            }
            Some("restore-gradle") => {
                renovo::lockfile::gradle::restore(&bytes, name, base, tree, commit)
            }
            _ => return Err("invalid command".into()),
        }?);
    }
    if matches!(command, Some("withdraw-local" | "restore-local")) && args.len() == 4 {
        let arg = |i: usize| args[i].to_str().ok_or("invalid revision");
        let restore = command == Some("restore-local");
        renovo::git::move_candidate(arg(1)?, arg(2)?, arg(3)?, restore)?;
        return output(&serde_json::json!({"restored":restore,"commit":arg(3)?}));
    }
    if command == Some("stage-check") && args.len() == 4 {
        let arg = |i: usize| args[i].to_str().ok_or("invalid revision");
        return output(&renovo::github::check_stage(arg(1)?, arg(2)?, arg(3)?)?);
    }
    if command == Some("gitlab-status-replay") && args.len() == 1 {
        return output(&renovo::gitlab::replay(io::stdin().lock())?);
    }
    if command == Some("gitlab-status") && args.len() == 1 {
        return output(&renovo::gitlab::status(io::stdin().lock())?);
    }
    if command == Some("github-status") && args.len() == 1 {
        return output(&renovo::github::status(io::stdin().lock())?);
    }
    if command == Some("github-stage") && args.len() == 1 {
        return output(&renovo::github::stage(io::stdin().lock())?);
    }
    if command == Some("github-draft") && args.len() == 1 {
        return output(&renovo::github::draft(io::stdin().lock())?);
    }
    #[cfg(unix)]
    if command == Some("lookup-paired") && args.len() == 1 {
        #[cfg(target_os = "linux")]
        isolation::paired::require_private_process()
            .map_err(|_| "paired metadata lookup failed")?;
        let mut input = zeroize::Zeroizing::new(vec![0_u8; 64 * 1024 + 1]);
        let mut size = 0;
        while size < input.len() {
            let n = io::stdin()
                .read(&mut input[size..])
                .map_err(|_| "invalid metadata input")?;
            if n == 0 {
                break;
            }
            size += n;
        }
        if size == 0 || size == input.len() {
            return Err("invalid metadata input".into());
        }
        let versions = isolation::paired::run(
            &input[..size],
            std::time::Duration::from_secs(30),
            &renovo::sandbox::Cancellation::default(),
        )
        .map_err(|_| "paired metadata lookup failed")?;
        return output(&versions);
    }
    #[cfg(unix)]
    if matches!(command, Some("lookup-channel" | "public-channel")) && args.len() == 1 {
        use std::os::fd::AsFd;
        let fd = io::stdout()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|_| "invalid gateway channel")?;
        if command == Some("public-channel") {
            return isolation::lookup::serve_cli_channel(io::stdin().lock(), fd.into(), true)
                .map_err(|_| "public metadata gateway failed".into());
        }
        return isolation::lookup::serve_cli_channel(io::stdin().lock(), fd.into(), false)
            .map_err(|_| "metadata gateway failed".into());
    }
    #[cfg(unix)]
    if command == Some("read-channel") && args.len() == 1 {
        use std::os::fd::AsFd;
        #[cfg(target_os = "linux")]
        isolation::paired::require_private_process().map_err(|_| "invalid worker channel")?;
        let fd = io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|_| "invalid worker channel")?;
        let socket = std::os::unix::net::UnixStream::from(fd);
        if !socket.local_addr().is_ok_and(|a| a.is_unnamed())
            || !socket.peer_addr().is_ok_and(|a| a.is_unnamed())
        {
            return Err("invalid worker channel".into());
        }
        let worker = isolation::channel::Worker::from_fd(socket.into());
        // Keep the response within the broker's compact JSON byte budget.
        use std::io::Write;
        let versions = worker
            .releases(std::time::Duration::from_secs(30))
            .map_err(|_| "metadata worker failed")?;
        let mut sink = io::BufWriter::new(io::stdout().lock());
        serde_json::to_writer(&mut sink, &versions).map_err(|_| "output failed")?;
        return sink.flush().map_err(|_| "output failed".into());
    }
    if command == Some("lookup") && args.len() == 2 && args[1] == "--check-route" {
        let error = "metadata route check failed";
        #[cfg(target_os = "linux")]
        isolation::paired::require_private_process().map_err(|_| error)?;
        isolation::lookup::check_route(io::stdin().lock()).map_err(|_| error)?;
        return output(&serde_json::json!({"routes_checked": 1}));
    }
    if command == Some("lookup") && args.len() == 1 {
        #[cfg(target_os = "linux")]
        isolation::paired::require_private_process().map_err(|_| "metadata lookup failed")?;
        return output(
            &isolation::lookup::run(io::stdin().lock()).map_err(|_| "metadata lookup failed")?,
        );
    }
    if command == Some("snapshot") {
        let paths = args[1..]
            .iter()
            .map(|p| p.to_str().map(String::from).ok_or("invalid path"))
            .collect::<Result<Vec<_>, _>>()?;
        let (revision, mut files) = renovo::git::capture(&paths)?;
        let configs: Vec<_> = [
            "renovate.json",
            "renovate.json5",
            ".github/renovate.json",
            ".github/renovate.json5",
        ]
        .iter()
        .filter_map(|key| files.remove(*key))
        .collect();
        if configs.len() > 1 {
            return Err("ambiguous configuration".into());
        }
        let config = configs.first().map_or("{}", String::as_str);
        return output(
            &serde_json::json!({"files":files,"revision":revision,"config":config,"releases":{}}),
        );
    }
    let age_buffer =
        command == Some("migrate") && args.iter().skip(1).any(|v| v == "--renovate-age-buffer");
    let npm_auto = command == Some("migrate") && args.iter().skip(1).any(|v| v == "--npm-auto");
    let migration_options = command == Some("migrate")
        && args.len() == 1 + usize::from(age_buffer) + usize::from(npm_auto);
    let recover = args.len() == 3 && args[1] == "--recover";
    let provider_check =
        cfg!(unix) && command == Some("check-provider") && (args.len() == 2 || recover);
    if !(migration_options || provider_check)
        && !matches!(
            (command, args.len()),
            (
                Some(
                    "plan"
                        | "plan-evidence"
                        | "plan-renovate-defaults"
                        | "plan-public"
                        | "extract"
                        | "migrate"
                        | "inspect-config"
                        | "reconcile"
                        | "receipt"
                        | "verify-npm"
                        | "lifecycle"
                        | "dashboard"
                        | "artifacts"
                        | "artifact-stats"
                        | "artifact-memory"
                        | "provider"
                        | "verify-cargo"
                        | "verify-bundler"
                        | "scm"
                ),
                1
            ) | (Some("patch" | "releases" | "releases-quay-catalog"), 2)
                | (Some("releases-for" | "releases-for-plan"), 3)
                | (
                    Some(
                        "branch"
                            | "branch-locked"
                            | "branch-verified"
                            | "resolve-locked"
                            | "branch-npm"
                            | "branch-npm-verified"
                    ),
                    3
                )
        )
    {
        return Err("usage: renovo COMMAND [ARGUMENTS] (see renovo --help)".into());
    }
    #[cfg(target_os = "linux")]
    if matches!(
        command,
        Some("artifacts" | "artifact-memory" | "artifact-stats" | "resolve-locked")
    ) {
        check_sandbox_launcher()?;
    }
    if command == Some("provider") {
        return renovo::protocol::respond_reader(
            &renovo::protocol::Native,
            io::stdin().lock(),
            io::stdout().lock(),
        )
        .map_err(String::from);
    }
    let mut data = Vec::new();
    let locked = matches!(
        command,
        Some(
            "branch-locked"
                | "branch-verified"
                | "resolve-locked"
                | "branch-npm"
                | "branch-npm-verified"
        )
    );
    // Large typed requests go straight to their deserializer. Only raw commands
    // need to retain the envelope for downstream handlers.
    if !locked
        && !matches!(
            command,
            Some(
                "plan"
                    | "plan-evidence"
                    | "plan-renovate-defaults"
                    | "extract"
                    | "patch"
                    | "branch"
                    | "plan-public"
                    | "check-provider"
            )
        )
    {
        io::stdin()
            .take(MAX + 1)
            .read_to_end(&mut data)
            .map_err(|_| "snapshot read failed")?;
        if data.len() as u64 > MAX {
            return Err("snapshot exceeds 16 MiB".into());
        }
    }
    #[cfg(unix)]
    if provider_check {
        use renovo::protocol::{audit, client::Client, process};
        use std::time::Duration;
        #[cfg(target_os = "linux")]
        renovo::isolation::paired::require_private_descriptors()
            .map_err(|_| "provider unavailable")?;
        let executable = std::path::Path::new(&args[1 + usize::from(recover)]);
        let input: Input = snapshot(io::stdin().lock(), "invalid snapshot")?;
        if input.node_index.is_some() {
            return Err("Node index requires offline plan or patch".into());
        }
        if input.github_release_pages.is_some() {
            return Err("GitHub release pages require offline plan or patch".into());
        }
        if input.npm_packuments.is_some() {
            return Err("npm packuments require offline plan or patch".into());
        }
        if input.pypi_projects.is_some() {
            return Err("PyPI projects require offline plan or patch".into());
        }
        if input.html_cdnjs.is_some() {
            return Err("HTML cdnjs requires offline plan or patch".into());
        }
        if input.crate_sparse.is_some() {
            return Err("crate sparse index requires offline plan or patch".into());
        }
        if input.helm_index.is_some() {
            return Err("Helm index requires offline plan or patch".into());
        }
        if input.maven_literal.is_some() {
            return Err("Maven literal metadata requires offline plan or patch".into());
        }
        if input.hex_public.is_some() {
            return Err("public Hex metadata requires offline plan or patch".into());
        }
        if input.packagist_p2.is_some() {
            return Err("Packagist P2 requires offline plan or patch".into());
        }
        if input.rubygems_literal.is_some() {
            return Err("RubyGems metadata requires offline plan or patch".into());
        }
        if input.puppet_forge.is_some() {
            return Err("Puppet Forge metadata requires offline plan or patch".into());
        }
        if input.jenkins_plugins.is_some() {
            return Err("Jenkins plugin metadata requires offline plan or patch".into());
        }
        if input.dotnet_sdk_index.is_some() {
            return Err("SDK index metadata requires offline plan or patch".into());
        }
        if input.nuget_v3_registration.is_some() {
            return Err("NuGet V3 metadata requires offline plan or patch".into());
        }
        if input.fvm_linux.is_some() {
            return Err("Flutter Linux metadata requires offline plan or patch".into());
        }
        if input.ruby_version_index.is_some() {
            return Err("Ruby release metadata requires offline plan or patch".into());
        }
        if input.galaxy_role.is_some() {
            return Err("Galaxy roles require offline plan or patch".into());
        }
        drop(data);
        let session = process::Session::new(executable, Duration::from_secs(60), recover)
            .map_err(|_| "provider unavailable")?;
        let prepared = audit::prepare(audit::Snapshot {
            files: &input.files,
            config: &input.config,
            presets: &input.presets,
            releases: &input.releases,
            time: input.time.as_ref(),
            sources: input.sources.as_ref(),
        })?;
        let peer = Client::connect(|request, reply| session.exchange(request, reply))
            .map_err(|_| "provider unavailable")?;
        let report = prepared.compare(&peer)?;
        return output(&report);
    }
    match command {
        Some("releases-quay-catalog") => {
            let package = args[1].to_str().ok_or("invalid package")?;
            return output(
                &renovo::registry::planning_quay_pages(package, &data)
                    .map_err(|_| "invalid metadata")?,
            );
        }
        Some("releases-for" | "releases-for-plan") => {
            let source = args[1].to_str().ok_or("invalid datasource")?;
            let package = args[2].to_str().ok_or("invalid package")?;
            let names = if command == Some("releases-for-plan") {
                renovo::registry::planning_releases_for(source, package, &data)
            } else {
                renovo::registry::releases_for(source, package, &data)
            };
            return output(&names.map_err(|_| "invalid metadata")?);
        }
        Some("artifact-memory") => return output(&renovo::dispatch::artifact_memory(&data)?),
        Some("artifact-stats") => {
            let mut stats = renovo::dispatch::DispatchStats::default();
            let result = renovo::dispatch::artifact_stats(&data, &mut stats);
            output(&serde_json::json!({"schema":1,"success":result.is_ok(),"stats":stats}))?;
            return result.map_err(String::from);
        }
        Some("artifacts") => return output(&renovo::dispatch::artifacts(&data)?),
        Some("dashboard") => {
            use renovo::reconcile::{dashboard, lifecycle};
            use sha2::{Digest, Sha256};
            let report = lifecycle::evaluate(&data).map_err(|_| "invalid lifecycle state")?;
            let Some(entries) = report.dashboard_update else {
                return output(
                    &serde_json::json!({"expected_base":report.expected_base,"proposal":null}),
                );
            };
            let rendered = dashboard::render(&report.expected_base, &entries)
                .map_err(|_| "invalid dashboard")?;
            let digest = format!("{:x}", Sha256::digest(rendered.body().as_bytes()));
            return output(&serde_json::json!({"expected_base":report.expected_base,
                "proposal":{"body":rendered.body(),"sha256":digest}}));
        }
        Some("lifecycle") => {
            return output(
                &renovo::reconcile::lifecycle::evaluate(&data)
                    .map_err(|_| "invalid lifecycle state")?,
            );
        }
        Some("scm") => return output(&renovo::scm::decisions(&data)?),
        Some("verify-bundler") => {
            return output(
                &renovo::lockfile::bundler::validate_request(&data)
                    .map_err(|_| "lock verification failed")?,
            );
        }
        Some("verify-cargo") => {
            return output(
                &renovo::lockfile::cargo::validate_request(&data)
                    .map_err(|_| "lock verification failed")?,
            );
        }
        Some("receipt") => return output(&renovo::lockfile::receipt::fetch(&data)?),
        Some("verify-npm") => {
            return output(
                &renovo::lockfile::validate_request(&data)
                    .map_err(|_| "lock verification failed")?,
            );
        }
        Some("inspect-config") => {
            let config = std::str::from_utf8(&data).map_err(|_| "invalid configuration")?;
            return output(&planner::inspect::inspect(config));
        }
        Some("migrate") => {
            let config = std::str::from_utf8(&data).map_err(|_| "invalid configuration")?;
            let migrated = if age_buffer {
                let first = planner::migrate::migrate_with_renovate_age_buffer(config)
                    .map_err(|_| "migration failed")?;
                if npm_auto {
                    planner::migrate::migrate_with_npm_auto(&first)
                } else {
                    Ok(first)
                }
            } else if npm_auto {
                planner::migrate::migrate_with_npm_auto(config)
            } else {
                planner::migrate::migrate(config)
            }
            .map_err(|_| "migration failed")?;
            return std::io::Write::write_all(&mut io::stdout().lock(), migrated.as_bytes())
                .map_err(|_| "output failed".into());
        }
        Some("releases") => {
            let source = args[1].to_str().ok_or("invalid datasource")?;
            return output(
                &renovo::registry::releases(source, &data).map_err(|_| "invalid metadata")?,
            );
        }
        Some("reconcile") => {
            let state: Reconciliation =
                serde_json::from_slice(&data).map_err(|_| "invalid state")?;
            return output(&renovo::reconcile::reconcile(
                &state.desired,
                &state.open,
                state.complete,
            )?);
        }
        _ => {}
    }
    let mut approval = None;
    let (mut input, artifacts) = if command == Some("plan-public") {
        let request: PublicInput = snapshot(io::stdin().lock(), "invalid public plan")?;
        if !request.snapshot.releases.is_empty() {
            return Err("public plan requires empty releases".into());
        }
        approval = Some((request.repository, request.permits));
        (request.snapshot, None)
    } else if locked {
        let LockedInput {
            snapshot,
            candidates,
            runtime,
            trusted,
            archives,
            payloads,
        } = snapshot(io::stdin().lock(), "invalid locked request")?;
        if snapshot.revision.is_none() {
            return Err("missing snapshot revision".into());
        }
        if (command == Some("branch-verified")) != payloads.is_some()
            || !matches!(
                (command, &candidates, &runtime, &archives),
                (Some("branch-npm"), None, None, None)
                    | (Some("branch-npm-verified"), None, None, Some(_))
                    | (
                        Some("branch-locked" | "branch-verified"),
                        Some(_),
                        None,
                        None
                    )
                    | (Some("resolve-locked"), None, Some(_), None)
            )
        {
            return Err("invalid artifact source".into());
        }
        (
            snapshot,
            Some((candidates, runtime, trusted, archives, payloads)),
        )
    } else {
        (snapshot(io::stdin().lock(), "invalid snapshot")?, None)
    };
    drop(data);
    if input.node_index.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Node index requires offline plan or patch".into());
    }
    if input.github_release_pages.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("GitHub release pages require offline plan or patch".into());
    }
    if input.npm_packuments.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("npm packuments require offline plan or patch".into());
    }
    if input.pypi_projects.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("PyPI projects require offline plan or patch".into());
    }
    if input.html_cdnjs.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("HTML cdnjs requires offline plan or patch".into());
    }
    if input.crate_sparse.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("crate sparse index requires offline plan or patch".into());
    }
    if input.helm_index.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Helm index requires offline plan or patch".into());
    }
    if input.maven_literal.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Maven literal metadata requires offline plan or patch".into());
    }
    if input.hex_public.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("public Hex metadata requires offline plan or patch".into());
    }
    if input.packagist_p2.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Packagist P2 requires offline plan or patch".into());
    }
    if input.rubygems_literal.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("RubyGems metadata requires offline plan or patch".into());
    }
    if input.puppet_forge.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Puppet Forge metadata requires offline plan or patch".into());
    }
    if input.jenkins_plugins.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Jenkins plugin metadata requires offline plan or patch".into());
    }
    if input.dotnet_sdk_index.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("SDK index metadata requires offline plan or patch".into());
    }
    if input.nuget_v3_registration.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("NuGet V3 metadata requires offline plan or patch".into());
    }
    if input.fvm_linux.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Flutter Linux metadata requires offline plan or patch".into());
    }
    if input.ruby_version_index.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Ruby release metadata requires offline plan or patch".into());
    }
    if input.galaxy_role.is_some() && !matches!(command, Some("plan" | "patch")) {
        return Err("Galaxy roles require offline plan or patch".into());
    }
    let prepared = if command == Some("plan-renovate-defaults") {
        planner::prepare_renovate_defaults(&input.config, &input.presets)
    } else if command == Some("plan") && args.len() == 1 {
        planner::prepare_read_only_plan(&input.config, &input.presets)
    } else {
        planner::prepare(&[&input.config], &input.presets)
    };
    let (mut policy, custom) = prepared.map_err(|_| "invalid or unsupported config")?;
    let html = renovo::publish::ObservedHtml::bind(&mut input)?;
    drop(std::mem::take(&mut input.config));
    drop(std::mem::take(&mut input.presets));
    let mut deps = Vec::new();
    for (path, source) in &input.files {
        if !renovo::git::valid_path(path) {
            return Err("invalid path".into());
        }
        deps.extend(
            custom
                .extract(path, source)
                .map_err(|_| "custom extraction failed")?,
        );
        deps.extend(
            providers::extract_in_snapshot(path, &input.files)
                .map_err(|_| "manifest parsing failed")?,
        );
    }
    if command == Some("extract") {
        return output(&deps);
    }
    if let Some(editor) = &html {
        editor.attach(&mut deps)?;
    }
    let mut node_edits = None;
    if input.github_release_pages.is_some()
        || input.node_index.is_some()
        || input.npm_packuments.is_some()
        || input.pypi_projects.is_some()
        || input.crate_sparse.is_some()
        || input.helm_index.is_some()
        || input.hex_public.is_some()
        || input.maven_literal.is_some()
        || input.galaxy_role.is_some()
        || input.packagist_p2.is_some()
        || input.rubygems_literal.is_some()
        || input.puppet_forge.is_some()
        || input.jenkins_plugins.is_some()
        || input.dotnet_sdk_index.is_some()
        || input.nuget_v3_registration.is_some()
        || input.fvm_linux.is_some()
        || input.ruby_version_index.is_some()
    {
        (policy, node_edits) = policy.with_supplied_releases(&mut input, &deps)?;
    }
    let dependencies = deps.len();
    let scoped = policy
        .workspace(deps, &input.files)
        .map_err(|_| "invalid workspace graph")?;
    let scoped = if let Some((repository, permits)) = approval {
        let scoped = scoped.public_scope(input.time.as_ref(), input.sources.as_ref())?;
        #[cfg(unix)]
        let collect = isolation::public::collect_paired;
        #[cfg(not(unix))]
        let collect = isolation::public::collect;
        input.releases = collect(&repository, permits, scoped.dependencies())?;
        scoped
    } else {
        scoped
    };
    let (report, graph, completeness) = scoped.plan_with_completeness(
        &input.releases,
        input.time.as_ref(),
        input.sources.as_ref(),
    )?;
    drop(input.releases);
    drop(input.sources);
    drop(input.time);
    let planner::PlanReport {
        groups,
        mut warnings,
        display_names,
    } = report;
    warnings.extend(graph.warnings);
    warnings.sort_unstable();
    warnings.dedup();
    if args.len() > 1 {
        if !warnings.is_empty() {
            return Err("incomplete lookup".into());
        }
        let group = groups
            .iter()
            .find(|g| args[1].to_str() == Some(g.name.as_str()))
            .ok_or("unknown group")?;
        if artifacts.is_none() {
            renovo::publish::check_unpaired_solver_companions(group, &input.files)?;
        }
        let mut staged = match &html {
            Some(editor) => editor.patch(group, &input.files, &custom)?,
            None => renovo::publish::reconstruct_with(group, &input.files, &custom)?,
        };
        if command == Some("patch") {
            if let Some(edits) = &node_edits {
                edits.normalize(group, &input.files, &mut staged)?;
            }
            return output(&staged);
        }
        let base = args[2].to_str().ok_or("invalid revision")?;
        let expected = input.revision.as_deref().unwrap_or(base);
        let patch =
            renovo::publish::validate_with(group, &input.files, &staged, expected, base, &custom)?;
        drop(staged);
        let patch = if let Some((candidates, runtime, trusted, archives, payloads)) = artifacts {
            if graph.workspaces.iter().any(|workspace| {
                workspace
                    .shared_lock
                    .as_ref()
                    .is_some_and(|lock| lock.affected_groups.contains_key(&group.name))
            }) {
                return Err("shared workspace locks are unsupported".into());
            }
            let candidates = if matches!(command, Some("branch-npm" | "branch-npm-verified")) {
                renovo::lockfile::native::npm(&input.files, &trusted)?
            } else if let Some(runtime) = runtime {
                renovo::git::check_npm_companions(&patch)?;
                let required = renovo::lockfile::batch::paths(group)?;
                if required.iter().any(|p| !input.files.contains_key(p)) {
                    return Err("missing base lock".into());
                }
                let paths: Vec<_> = patch.files().keys().cloned().chain(required).collect();
                let (observed, originals) = renovo::git::capture(&paths)?;
                if observed != base || originals.iter().any(|(k, v)| input.files.get(k) != Some(v))
                {
                    return Err("stale resolver input".into());
                }
                renovo::lockfile::batch::resolver_inputs(group, &originals, &trusted)
                    .map_err(|_| "invalid locked resolver input")?;
                renovo::dispatch::generate(&runtime, group, &originals)?
            } else {
                candidates.ok_or("missing lock candidates")?
            };
            let checked = renovo::publish::validate_owned_locks(
                group,
                &input.files,
                candidates,
                &trusted,
                patch,
                base,
                payloads.as_deref(),
            )
            .map_err(|_| "artifact verification failed")?;
            if let Some(archives) = archives {
                renovo::lockfile::shared::verify_archives(group, &trusted, &archives)
                    .map_err(|_| "npm archive verification failed")?;
            }
            checked
        } else {
            patch
        };
        return output(&renovo::git::create_branch(&patch, &input.files)?);
    }
    let mut plans = Vec::with_capacity(groups.len());
    for group in &groups {
        let jobs = isolation::job_views(group)?;
        let checked_files = match &html {
            Some(editor) => editor.check(group, &input.files, &custom)?,
            None => renovo::publish::check_plan(group, &input.files, &custom)?,
        };
        if let Some(edits) = &node_edits {
            edits.check(group, &input.files, &custom)?;
        }
        plans.push(Plan {
            display_group_name: display_names
                .as_ref()
                .map(|names| names.get(&group.name).map(String::as_str)),
            checked_files,
            jobs,
            name: &group.name,
        });
    }
    drop(input.files);
    let report = Report {
        dependencies,
        groups: plans,
        schema: 1,
        warnings,
        workspaces: graph.workspaces,
    };
    if command == Some("plan-renovate-defaults") {
        return output(&ProjectedDefaultsReport {
            scope: "npm_auto_and_release_age_buffer",
            additional_supported_default_versionings: [
                "helm",
                "hashicorp",
                "nuget",
                "cargo",
                "ruby",
                "pep440",
                "maven",
                "gradle",
                "github-actions",
                "composer",
                "bazel-module",
                "devbox",
                "elm",
                "hex",
            ],
            evidence: ReportWithEvidence {
                report,
                completeness,
            },
        });
    }
    if command == Some("plan-evidence") {
        return output(&ReportWithEvidence {
            report,
            completeness,
        });
    }
    output(&report)
}

#[derive(serde::Serialize)]
struct Plan<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    display_group_name: Option<Option<&'a str>>,
    checked_files: Vec<&'a str>,
    jobs: Vec<isolation::JobView<'a>>,
    name: &'a str,
}

#[derive(serde::Serialize)]
struct Report<'a> {
    dependencies: usize,
    groups: Vec<Plan<'a>>,
    schema: u8,
    warnings: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    workspaces: Vec<renovo::workspace::Workspace>,
}

#[derive(serde::Serialize)]
struct ReportWithEvidence<'a> {
    #[serde(flatten)]
    report: Report<'a>,
    #[serde(flatten)]
    completeness: planner::PlanCompleteness,
}

#[derive(serde::Serialize)]
struct ProjectedDefaultsReport<'a> {
    scope: &'static str,
    additional_supported_default_versionings: [&'static str; 14],
    #[serde(flatten)]
    evidence: ReportWithEvidence<'a>,
}

fn output(report: &impl serde::Serialize) -> Result<(), String> {
    use std::io::Write;
    let mut sink = io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer_pretty(&mut sink, report).map_err(|_| "output failed")?;
    sink.flush().map_err(|_| "output failed".into())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("renovo: {e}");
            ExitCode::FAILURE
        }
    }
}
