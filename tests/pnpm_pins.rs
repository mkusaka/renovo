use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::lockfile::pnpm::pins::{Preview, preview};
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MANIFEST: &str = r#"{"description":"^1.0.0","devDependencies":{"@org/dev":"^1.0.0","extra":"~0.1.0","fixed":"0.9.2"},"peerDependencies":{"@org/dev":"*"},"packageManager":"pnpm@12.26.0"}"#;
const TOOL: &str = "---\nlockfileVersion: '9.0'\n\nimporters:\n\n  .:\n    configDependencies: {}\n    packageManagerDependencies:\n      pnpm:\n        specifier: 12.26.0\n        version: 12.26.0\n\npackages:\n\n  pnpm@12.26.0:\n    hasBin: true\n\nsnapshots:\n\n  pnpm@12.26.0: {}\n\n---\n";

fn graph() -> String {
    let digest = STANDARD.encode([42; 64]);
    format!(
        r#"lockfileVersion: '9.0'

settings:
  autoInstallPeers: true
  excludeLinksFromLockfile: false

importers:

  .:
    devDependencies:
      '@org/dev':
        specifier: ^1.0.0
        version: 1.2.3(extra@0.1.3)
      extra:
        specifier: ~0.1.0
        version: 0.1.3
      fixed:
        specifier: 0.9.2
        version: 0.9.2

packages:

  '@org/dev@1.2.3':
    resolution: {{integrity: sha512-{digest}}}

  extra@0.1.3:
    resolution: {{integrity: sha512-{digest}}}

  fixed@0.9.2:
    resolution: {{integrity: sha512-{digest}}}

snapshots:

  '@org/dev@1.2.3(extra@0.1.3)':
    dependencies:
      extra: 0.1.3

  extra@0.1.3: {{}}

  fixed@0.9.2: {{}}
"#
    )
}

fn run(manifest: &str, lock: &str) -> Result<Preview, &'static str> {
    let input = json!({"schema":1,"manifest":manifest,"lock":lock}).to_string();
    preview(input.as_bytes())
}

#[test]
fn pins_only_direct_ranges_and_preserves_the_tool_document() -> Result<(), &'static str> {
    for prefix in ["", TOOL] {
        let lock = format!("{prefix}{}", graph());
        let first = run(MANIFEST, &lock)?;
        assert_eq!(first.pins, 2);
        assert_eq!(
            first.manifest,
            MANIFEST
                .replace(r#""@org/dev":"^1.0.0""#, r#""@org/dev":"1.2.3""#)
                .replace("~0.1.0", "0.1.3")
        );
        assert_eq!(
            first.lock,
            lock.replace("^1.0.0", "1.2.3").replace("~0.1.0", "0.1.3")
        );
        let second = run(&first.manifest, &first.lock)?;
        assert_eq!(second.pins, 0);
        assert_eq!(second.lock, first.lock);
        assert_eq!(second.manifest, first.manifest);
    }
    Ok(())
}

#[test]
fn malformed_ambiguous_or_stale_inputs_never_yield_partial_pins() {
    for lock in [
        graph().replace("sha512-", "sha1-"),
        graph().replace("0.1.3", "0.2.0"),
        graph().replace("extra@0.1.3: {}", "extra@0.1.3: {}\n  extra@0.1.3: {}"),
        graph().replace("extra@0.1.3: {}", "extra@0.1.4: {}"),
        graph().replacen("(extra@0.1.3)", "", 1),
        graph().replace(
            "devDependencies:",
            "devDependencies:\n      extra:\n        specifier: ~0.1.0\n        version: 0.1.3",
        ),
        graph().replace("packages:", "other: {}\npackages:"),
        format!("{TOOL}{TOOL}{}", graph()),
        format!("{TOOL}{}", graph()).replace("12.26.0", "12.26.1"),
    ] {
        assert!(run(MANIFEST, &lock).is_err());
    }
    for manifest in [
        MANIFEST.replace("~0.1.0", "~0.1.1"),
        MANIFEST.replace("~0.1.0", r#"\u007e0.1.0"#),
        MANIFEST.replace("~0.1.0", "*"),
        MANIFEST.replace(r#""fixed""#, r#""fixed":"0.9.2","fixed""#),
        MANIFEST.replace("peerDependencies", "dependencies"),
    ] {
        assert!(run(&manifest, &graph()).is_err());
    }
}

#[test]
fn tool_graph_cannot_borrow_missing_records_from_the_project() -> Result<(), &'static str> {
    let tool = TOOL
        .replace("packages:\n\n", "packages:\n\n  fixed@0.9.2:\n    hasBin: true\n\n")
        .replace("  pnpm@12.26.0: {}", "  fixed@0.9.2:\n    optional: true\n\n  pnpm@12.26.0:\n    optionalDependencies:\n      fixed: 0.9.2");
    let valid = format!("{tool}{}", graph());
    assert!(run(MANIFEST, &valid)?.lock.starts_with(&tool));
    for changed in [
        tool.replacen("pnpm@12.26.0:", "pnpm@12.26.1:", 1),
        tool.replace(
            "pnpm@12.26.0:\n    optionalDependencies",
            "pnpm@12.26.1:\n    optionalDependencies",
        ),
        tool.replace("      fixed: 0.9.2", "      fixed: 0.9.3"),
        tool.replace("  fixed@0.9.2:\n    hasBin: true\n\n", ""),
        tool.replace("  fixed@0.9.2:\n    optional: true\n\n", ""),
        tool.replace("  fixed@0.9.2:\n    optional: true", "  fixed@0.9.2: {}"),
        tool.replace(
            "  fixed@0.9.2:\n    hasBin: true",
            "  fixed@0.9.2:\n    hasBin: true\n\n  fixed@0.9.2:\n    hasBin: true",
        ),
    ] {
        assert!(run(MANIFEST, &format!("{changed}{}", graph())).is_err());
    }
    Ok(())
}

#[test]
fn cli_rejects_extra_fields_without_disclosing_input() -> Result<(), Box<dyn std::error::Error>> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("preview-pnpm-dev-pins")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let input = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"write":"private-sentinel"});
    child
        .stdin
        .take()
        .ok_or("stdin")?
        .write_all(input.to_string().as_bytes())?;
    let out = child.wait_with_output()?;
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)?
            .contains("invalid or unsupported pnpm development pin preview")
    );
    Ok(())
}

fn mixed() -> (String, String) {
    let manifest = MANIFEST.replace(
        r#""devDependencies":{"@org/dev":"^1.0.0","extra""#,
        r#""dependencies":{"@org/dev":"^1.0.0"},"devDependencies":{"extra""#,
    );
    let lock = graph()
        .replace("    devDependencies:", "    dependencies:")
        .replace(
            "      extra:\n        specifier:",
            "    devDependencies:\n      extra:\n        specifier:",
        )
        .replace("(extra@0.1.3)", "(extra@0.1.3(fixed@0.9.2))")
        .replace(
            "  extra@0.1.3: {}",
            "  extra@0.1.3: {}\n\n  extra@0.1.3(fixed@0.9.2): {}",
        );
    (manifest, lock)
}

#[test]
fn mixed_importer_keeps_ranged_runtime_peers_and_nested_contexts() -> Result<(), &'static str> {
    let (manifest, original) = mixed();
    let pretty = original
        .replace('\'', "\"")
        .replace("importers:\n\n", "importers:\n")
        .replace("packages:\n\n", "packages:\n")
        .replace("snapshots:\n\n", "snapshots:\n")
        .replace(
            "    resolution: {integrity: ",
            "    resolution:\n      {\n        integrity: ",
        )
        .replace("==}", "==,\n      }");
    for lock in [original, pretty] {
        let result = run(&manifest, &lock)?;
        assert_eq!(result.pins, 1);
        assert_eq!(result.manifest, manifest.replace("~0.1.0", "0.1.3"));
        assert_eq!(result.lock, lock.replace("~0.1.0", "0.1.3"));
        assert_eq!(run(&result.manifest, &result.lock)?.pins, 0);
    }
    Ok(())
}

#[test]
fn root_peers_need_a_direct_importer_binding_and_keep_their_original_specifier()
-> Result<(), &'static str> {
    let (runtime, runtime_lock) = mixed();
    for (manifest, lock, pins) in [
        (MANIFEST.to_owned(), graph(), 2),
        (runtime, runtime_lock, 1),
    ] {
        for spec in ["*", "catalog:", "workspace:*"] {
            let original = manifest.replace(r#""*""#, &format!(r#""{spec}""#));
            let preview = run(&original, &lock)?;
            assert_eq!(preview.pins, pins);
            assert!(
                preview
                    .manifest
                    .contains(&format!(r#""peerDependencies":{{"@org/dev":"{spec}"}}"#))
            );
            let missing = original.replace(
                r#""peerDependencies":{"@org/dev""#,
                r#""peerDependencies":{"other""#,
            );
            assert!(run(&missing, &lock).is_err());
        }
    }
    for malformed in ["false", "null", r#""""#, "[]"] {
        assert!(run(&MANIFEST.replace(r#""*""#, malformed), &graph()).is_err());
    }
    Ok(())
}

#[test]
fn every_importer_peer_requires_its_own_package_and_exact_snapshot() -> Result<(), &'static str> {
    let (manifest, lock) = mixed();
    let context = "  extra@0.1.3(fixed@0.9.2): {}";
    // The bare extra@0.1.3 record is valid for the independent dev
    // dependency, but cannot stand in for the nested peer resolution.
    for missing in ["", "  extra@0.1.3(fixed@0.9.3): {}"] {
        assert!(run(&manifest, &lock.replace(context, missing)).is_err());
    }

    // The nested peer need not itself be a direct dependency.
    let peer_only = lock.replace("fixed@0.9.2)", "peer@0.9.2)");
    let snapshot = format!("{peer_only}\n  peer@0.9.2: {{}}\n");
    let record = format!(
        "  peer@0.9.2:\n    resolution: {{integrity: sha512-{}}}\n\n",
        STANDARD.encode([7; 64])
    );
    let complete = snapshot.replace("snapshots:", &format!("{record}snapshots:"));
    assert_eq!(run(&manifest, &complete)?.pins, 1);
    assert!(run(&manifest, &snapshot).is_err());
    assert!(run(&manifest, &complete.replace("  peer@0.9.2: {}", "")).is_err());
    let corrupt = complete.replace(&record, &record.replace("sha512-", "sha256-"));
    assert!(run(&manifest, &corrupt).is_err());

    // Sibling names are unique per peer context, not per lockfile.
    let duplicate = graph().replace("(extra@0.1.3)", "(extra@0.1.3)(extra@0.1.3)");
    assert!(run(MANIFEST, &duplicate).is_err());
    Ok(())
}

#[test]
fn snapshot_edges_bind_nested_aliases_and_optional_leaves_before_pinning()
-> Result<(), &'static str> {
    let digest = STANDARD.encode([73; 64]);
    let package =
        format!("  '@scope/child@2.0.0':\n    resolution: {{integrity: sha512-{digest}}}\n\n");
    let edge = "      renamed: '@scope/child@2.0.0(fixed@0.9.2)'";
    let child = "  '@scope/child@2.0.0(fixed@0.9.2)':\n    optionalDependencies:\n      extra: 0.1.3\n    transitivePeerDependencies:\n      - unbound-peer\n";
    // The cycle through extra must not require recursive graph traversal.
    let lock = graph()
        .replace("snapshots:", &format!("{package}snapshots:"))
        .replace(
            "  extra@0.1.3: {}",
            &format!("  extra@0.1.3:\n    dependencies:\n{edge}\n\n{child}"),
        );
    let result = run(MANIFEST, &lock)?;
    assert_eq!(result.pins, 2);
    assert_eq!(
        result.lock,
        lock.replace("^1.0.0", "1.2.3").replace("~0.1.0", "0.1.3")
    );
    for altered in [
        lock.replace(child, ""),
        lock.replace(&package, ""),
        lock.replace(&package, &package.replace("sha512-", "sha1-")),
        lock.replace(edge, &edge.replace("0.9.2", "0.9.3")),
        lock.replace(edge, &format!("{edge}\n{edge}")),
        lock.replace(edge, &format!("{edge}\n    optionalDependencies:\n{edge}")),
        lock.replace(
            "optionalDependencies:\n      extra: 0.1.3",
            "optionalDependencies:\n      extra: 0.1.4",
        ),
        lock.replace(edge, "      renamed: link:../unverified"),
        lock.replace("fixed@0.9.2: {}", "fixed@0.9.2: {}\n    optional: true"),
    ] {
        assert!(run(MANIFEST, &altered).is_err());
    }
    Ok(())
}

#[test]
fn unreachable_cycles_and_surplus_packages_are_not_part_of_the_importer() -> Result<(), &'static str>
{
    let digest = STANDARD.encode([23; 64]);
    let package = format!("  loopback@2.0.0:\n    resolution: {{integrity: sha512-{digest}}}\n\n");
    let isolated = graph().replace("snapshots:", &format!("{package}snapshots:"));
    assert!(run(MANIFEST, &isolated).is_err());
    for body in [" {}", "\n    dependencies:\n      loopback: 2.0.0"] {
        let lock = format!("{isolated}\n  loopback@2.0.0:{body}\n");
        assert!(run(MANIFEST, &lock).is_err());
        let reachable = lock.replace(
            "  fixed@0.9.2: {}",
            "  fixed@0.9.2:\n    dependencies:\n      loopback: 2.0.0",
        );
        assert_eq!(run(MANIFEST, &reachable)?.pins, 2);
    }
    Ok(())
}

#[test]
fn optional_importer_and_descendants_keep_ranges_and_require_correct_flags()
-> Result<(), &'static str> {
    let manifest = MANIFEST.replace(
        r#","fixed":"0.9.2""#,
        r#"},"optionalDependencies":{"fixed":"^0.9.0""#,
    );
    let lock = graph()
        .replace(
            "      fixed:\n        specifier: 0.9.2",
            "    optionalDependencies:\n      fixed:\n        specifier: ^0.9.0",
        )
        .replace("  fixed@0.9.2: {}", "  fixed@0.9.2:\n    optional: true");
    let result = run(&manifest, &lock)?;
    assert_eq!(result.pins, 2);
    assert_eq!(
        result.manifest,
        manifest
            .replace(r#""@org/dev":"^1.0.0""#, r#""@org/dev":"1.2.3""#)
            .replace("~0.1.0", "0.1.3")
    );
    assert_eq!(
        result.lock,
        lock.replace("^1.0.0", "1.2.3").replace("~0.1.0", "0.1.3")
    );
    let optional_peer = lock.replace("(extra@0.1.3)", "(extra@0.1.3)(fixed@0.9.2)");
    assert_eq!(run(&manifest, &optional_peer)?.pins, 2);
    assert!(
        run(
            &manifest,
            &optional_peer.replace(":\n    optional: true", ": {}")
        )
        .is_err()
    );
    let required = lock.replace(
        "      extra: 0.1.3",
        "      extra: 0.1.3\n      fixed: 0.9.2",
    );
    for bad in [
        lock.replace(":\n    optional: true", ": {}"),
        lock.replace("specifier: ^0.9.0", "specifier: ^0.9.1"),
        lock.replace("optionalDependencies:", "dependencies:"),
        required.clone(),
    ] {
        assert!(run(&manifest, &bad).is_err());
    }
    assert_eq!(
        run(
            &manifest,
            &required.replace(":\n    optional: true", ": {}")
        )?
        .pins,
        2
    );
    let child = format!(
        "  child@1.0.0:\n    resolution: {{integrity: sha512-{}}}\n\n",
        STANDARD.encode([11; 64])
    );
    let nested = lock
        .replace("snapshots:", &format!("{child}snapshots:"))
        .replace(
            "    optional: true",
            "    dependencies:\n      child: 1.0.0\n    optional: true",
        );
    assert_eq!(
        run(
            &manifest,
            &format!("{nested}\n  child@1.0.0:\n    optional: true\n")
        )?
        .pins,
        2
    );
    assert!(run(&manifest, &format!("{nested}\n  child@1.0.0: {{}}\n")).is_err());
    Ok(())
}

#[test]
fn dedupe_peer_setting_is_preserved_only_in_the_settings_block() -> Result<(), &'static str> {
    let (manifest, original) = mixed();
    let flag = "  dedupePeers: true\n";
    let selected = original.replace("  excludeLinks", &format!("{flag}  excludeLinks"));
    let expected = selected.replace("~0.1.0", "0.1.3");
    assert_eq!(run(&manifest, &selected)?.lock, expected);
    for bad in [
        selected.replace(flag, &flag.repeat(2)),
        selected.replace(flag, "  dedupePeers: false\n"),
        original.replace("importers:\n", &format!("importers:\n{flag}")),
    ] {
        assert!(run(&manifest, &bad).is_err());
    }
    Ok(())
}

#[test]
fn dev_pins_keep_corepack_integrity_without_rebinding_a_tool_document() -> Result<(), &'static str>
{
    let digest = "ce".repeat(64);
    let manifest = MANIFEST.replace("pnpm@12.26.0", &format!("pnpm@12.26.0+sha512.{digest}"));
    let first = run(&manifest, &graph())?;
    assert_eq!(first.pins, 2);
    assert!(
        first
            .manifest
            .contains(&format!("pnpm@12.26.0+sha512.{digest}"))
    );
    assert_eq!(run(&first.manifest, &first.lock)?.pins, 0);
    assert!(run(&manifest.replace(&digest, &digest[..127]), &graph()).is_err());
    assert!(run(&manifest, &format!("{TOOL}{}", graph())).is_err());
    Ok(())
}

#[test]
fn optional_peer_metadata_does_not_turn_a_direct_pin_into_an_optional_install()
-> Result<(), &'static str> {
    let manifest = MANIFEST.replace(
        r#""description":"^1.0.0""#,
        r#""peerDependenciesMeta":{"@org/dev":{"optional":true}}"#,
    );
    let pinned = run(&manifest, &graph())?;
    assert_eq!(pinned.pins, 2);
    assert!(
        pinned
            .manifest
            .contains(r#""peerDependenciesMeta":{"@org/dev":{"optional":true}}"#)
    );
    for invalid in [
        manifest.replace(r#""optional":true"#, r#""optional":"true""#),
        manifest.replace(
            r#""peerDependenciesMeta":{"@org/dev""#,
            r#""peerDependenciesMeta":{"extra""#,
        ),
    ] {
        assert!(run(&invalid, &graph()).is_err());
    }
    Ok(())
}

#[test]
fn stale_sibling_duplicate_identity_and_malformed_peer_context_block_all_edits() {
    let (manifest, lock) = mixed();
    for replacement in [
        "(extra@0.1.3(fixed@0.9.2)",
        "(extra@0.1.3)junk",
        "(extra@0.1.3(no-version))",
        &format!("{}{}", "(extra@0.1.3".repeat(9), ")".repeat(9)),
    ] {
        assert!(
            run(
                &manifest,
                &lock.replace("(extra@0.1.3(fixed@0.9.2))", replacement)
            )
            .is_err()
        );
    }
    assert!(run(&manifest, &lock.replace("^1.0.0", "^1.0.1")).is_err());
    assert!(run(&manifest, &lock.replace("1.2.3", "2.0.0")).is_err());
    assert!(
        run(
            &manifest,
            &lock.replacen("@org/dev@1.2.3", "@org/dev@1.2.4", 1)
        )
        .is_err()
    );
    assert!(
        run(
            &manifest.replace("@org/dev", "extra"),
            &lock.replace("@org/dev", "extra")
        )
        .is_err()
    );
    assert!(run(&manifest, &lock.replacen("fixed@0.9.2", "fixed@0.9.3", 1)).is_err());
}

#[test]
fn policy_mode_limits_the_scope_to_dev_ranges_and_still_checks_runtime()
-> Result<(), Box<dyn std::error::Error>> {
    use renovo::lockfile::pnpm::pins::preview_with_policy;
    let (manifest, lock) = mixed();
    let cfg = "{extends:['config:best-practices'],minimumReleaseAge:'7 days',automerge:true,platformAutomerge:false,packageRules:[{matchManagers:['npm'],matchDepTypes:['devDependencies'],matchUpdateTypes:['minor','patch'],groupName:'tools'}]}";
    let mut input = json!({"schema":1,"manifest":manifest,"lock":lock,"config":cfg});
    let report = preview_with_policy(input.to_string().as_bytes())?;
    assert_eq!(report.preview.pins, 1);
    assert_eq!(report.preview.manifest, manifest.replace("~0.1.0", "0.1.3"));
    assert!(!report.full_config_supported);
    input["lock"] = lock.replace("1.2.3", "2.0.0").into();
    assert!(preview_with_policy(input.to_string().as_bytes()).is_err());
    input["lock"] = lock.into();
    input["execute"] = true.into();
    assert!(preview_with_policy(input.to_string().as_bytes()).is_err());
    Ok(())
}

#[test]
fn subset_preview_validates_skipped_declarations_and_preserves_their_ranges()
-> Result<(), Box<dyn std::error::Error>> {
    use renovo::lockfile::pnpm::pins::{preview_selected, preview_with_policy};
    let config = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";
    let request = |manifest: &str, lock: &str| {
        json!({"schema":1,"manifest":manifest,"lock":lock,"config":config}).to_string()
    };
    let input = request(MANIFEST, &graph());
    assert!(preview_with_policy(input.as_bytes()).is_err());
    let result = preview_selected(input.as_bytes())?;
    assert_eq!(result.excluded_declarations, Some(1));
    assert_eq!(result.preview.pins, 1);
    assert_eq!(
        result.preview.manifest,
        MANIFEST.replace(r#""@org/dev":"^1.0.0""#, r#""@org/dev":"1.2.3""#)
    );
    assert!(result.preview.lock.contains("~0.1.0"));
    let repeat =
        preview_selected(request(&result.preview.manifest, &result.preview.lock).as_bytes())?;
    assert_eq!(repeat.preview.pins, 0);
    assert_eq!(repeat.preview.lock, result.preview.lock);
    let invalid = graph().replace("~0.1.0", "~0.2.0");
    assert!(preview_selected(request(MANIFEST, &invalid).as_bytes()).is_err());
    assert!(
        preview_selected(
            input
                .replace(
                    "matchDepNames:['extra']",
                    "matchDepTypes:['devDependencies']"
                )
                .as_bytes()
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn supplied_candidates_must_reproduce_the_full_policy_and_graph()
-> Result<(), Box<dyn std::error::Error>> {
    use renovo::lockfile::pnpm::pins::{preview_selected, verify_candidate};
    let config = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";
    let mut request = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":config});
    let subset = preview_selected(request.to_string().as_bytes())?;
    request["candidate_manifest"] = json!(subset.preview.manifest);
    request["candidate_lock"] = json!(subset.preview.lock);
    let verify = |value: &serde_json::Value, selected| {
        verify_candidate(value.to_string().as_bytes(), selected)
    };
    assert_eq!(
        serde_json::to_value(verify(&request, true)?)?,
        json!({"schema":1,"pins":1,"excluded_declarations":1,"repeat_pins":0,"full_config_supported":false})
    );
    assert!(verify(&request, false).is_err());

    // Preserve the same unsupported optional peer on both sides. A
    // byte-consistent selected edit must still fail the importer check.
    let optional_peer = |source: &str| {
        source.replace(
            r#""peerDependencies":{"@org/dev":"*"}"#,
            r#""peerDependencies":{"@org/dev":"*","other":"*"},"peerDependenciesMeta":{"other":{"optional":true}}"#,
        )
    };
    let unsupported = optional_peer(MANIFEST);
    assert_ne!(unsupported, MANIFEST);
    let mut stale = json!({"schema":1,"manifest":unsupported,"lock":graph(),"config":config});
    assert!(preview_selected(stale.to_string().as_bytes()).is_err());
    stale["candidate_manifest"] = json!(optional_peer(&subset.preview.manifest));
    stale["candidate_lock"] = json!(subset.preview.lock);
    assert!(verify(&stale, true).is_err());

    for field in ["manifest", "lock", "candidate_manifest", "candidate_lock"] {
        let mut changed = request.clone();
        changed[field] = json!(format!("{}\n", request[field].as_str().unwrap()));
        assert!(verify(&changed, true).is_err(), "{field}");
    }
    let mut unchanged = request.clone();
    unchanged["manifest"] = request["candidate_manifest"].clone();
    unchanged["lock"] = request["candidate_lock"].clone();
    assert!(verify(&unchanged, true).is_err());
    request["config"] = json!("{extends:[':pinDevDependencies']}");
    assert!(verify(&request, true).is_err());
    let all = preview_selected(
        json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":request["config"]})
            .to_string()
            .as_bytes(),
    )?;
    request["candidate_manifest"] = json!(all.preview.manifest);
    request["candidate_lock"] = json!(all.preview.lock);
    assert_eq!(verify(&request, false)?.pins, 2);
    request["unknown"] = json!(true);
    assert!(verify(&request, false).is_err());
    Ok(())
}

#[path = "support/pin_head.rs"]
mod pin_head;

#[test]
fn committed_policy_rejects_ambiguous_or_stale_originals() -> Result<(), Box<dyn std::error::Error>>
{
    let config = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";
    let input = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":config});
    let result = renovo::lockfile::pnpm::pins::preview_selected(input.to_string().as_bytes())?;
    pin_head::check(
        "verify-pnpm-dev-pins",
        "pnpm-lock.yaml",
        MANIFEST,
        &graph(),
        &result.preview.manifest,
        &result.preview.lock,
    )
}

#[test]
fn pnpm_current_age_uses_a_verified_root_and_full_peer_context() -> Result<(), String> {
    use renovo::planner::{TimeContext, plan_with_files};
    use std::collections::BTreeMap;
    let deps = renovo::providers::extract("package.json", MANIFEST)?;
    let config = r#"{rangeStrategy:'bump',groupName:'recent',ignoreDeps:['pnpm','fixed'],packageRules:[{matchCurrentAge:'>= 1 day',groupName:'older'}]}"#;
    let key = "npm:@org/dev";
    let time = TimeContext {
        now: 100000,
        published: BTreeMap::from([
            (key.into(), BTreeMap::from([("1.2.3".into(), 13600)])),
            (
                "npm:extra".into(),
                BTreeMap::from([("0.1.3".into(), 13601)]),
            ),
        ]),
    };
    let releases = BTreeMap::from([
        (key.into(), vec!["1.2.3".into(), "1.3.0".into()]),
        ("npm:extra".into(), vec!["0.1.3".into(), "0.2.0".into()]),
    ]);
    let check = |lock: String, extra: Option<&str>| {
        let mut files = BTreeMap::from([
            ("package.json".into(), MANIFEST.to_owned()),
            ("pnpm-lock.yaml".into(), lock),
        ]);
        if let Some(path) = extra {
            files.insert(path.into(), String::new());
        }
        plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&time),
            None,
            Some(&files),
        )
    };
    for lock in [graph(), format!("{TOOL}{}", graph())] {
        let (groups, warnings) = check(lock, None)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 2);
        for group in groups {
            assert_eq!(group.updates.len(), 1);
            let dep = &group.updates[0].dep;
            assert_eq!(
                group.name,
                if dep.name == "@org/dev" {
                    "older"
                } else {
                    "recent"
                }
            );
        }
    }
    for rival in ["pnpm-workspace.yaml", "yarn.lock", "package-lock.json"] {
        assert!(check(graph(), Some(rival)).is_err());
    }
    for stale in [
        graph().replacen("extra@0.1.3", "extra@0.1.4", 1),
        graph().replace("(extra@0.1.3)", "(ghost@0.1.3)"),
        graph().replace("specifier: ^1.0.0", "specifier: ~1.0.0"),
        graph().replace("sha512-", "sha256-"),
    ] {
        assert!(check(stale, None).is_err());
    }
    Ok(())
}
