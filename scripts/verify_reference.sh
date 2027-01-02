#!/usr/bin/env bash
# Trusted reference preparation only. Run on a disposable machine without credentials.
set -euo pipefail
binary=${1:-target/release/renovo}
# Tool diagnostics can contain local paths and registry settings. Keep a
# reviewed phase name and the exit status even when the command is silent.
abort_stage() {
  printf 'Reference preparation failed: %s (exit %d)\n' "$1" "$2" >&2
  exit "$2"
}
quiet() {
  local stage=$1
  shift
  "$@" >/dev/null 2>&1 || abort_stage "$stage" "$?"
}
capture() {
  local stage=$1 file=$2
  shift 2
  python3 -B "$@" 2>/dev/null > "$work/$file" || abort_stage "$stage capture" "$?"
}
same() {
  quiet "$1 snapshot comparison" cmp -s "fixtures/$2" "$work/$3"
}
work=$(mktemp -d 2>/dev/null) || abort_stage 'scratch allocation' "$?"
trap 'quiet cleanup rm -rf -- "$work"' EXIT
(
  set -eu
  quiet 'scratch selection' cd "$work"
  rev=f9ee0f07010bbb1d12c10a3119d24c4d916ff114
  quiet 'Renovate download' curl -qfsSL "https://codeload.github.com/renovatebot/renovate/tar.gz/$rev" -o renovate.tgz
  echo 'bef5ec52209c2b47529063225aa64fb77cc768d61cc178d301be64a952a3556f  renovate.tgz' | sha256sum -c - >/dev/null 2>&1 || abort_stage 'Renovate checksum' "$?"
  quiet 'Renovate extraction' tar -xzf renovate.tgz --strip-components=1
  quiet 'pnpm install' pnpm install --prod --no-optional --frozen-lockfile --ignore-scripts
  quiet 'emoji download' curl -qfsSL https://registry.npmjs.org/emojibase-data/-/emojibase-data-17.0.0.tgz -o emoji.tgz
  digest=$(openssl dgst -sha512 -binary emoji.tgz 2>/dev/null | openssl base64 -A 2>/dev/null) ||
    abort_stage 'emoji digest' "$?"
  test "$digest" = 'Yvgb5AWoHViHV/gq1qr5ZAarcBip+B27/ZLRsUJkbgAEaLlZ/fof9g882LTpmEpyhBNEC0m2SEmItljHsTygjA==' ||
    abort_stage 'emoji checksum' "$?"
  quiet 'emoji directory creation' mkdir -p node_modules/emojibase-data
  quiet 'emoji extraction' tar -xzf emoji.tgz --strip-components=1 -C node_modules/emojibase-data package/en/shortcodes/github.json
  quiet 'Renovate import generation' node tools/generate-imports.mjs
)
# Check the public fixture as opaque bytes. Never install or unpack this archive.
quiet 'leaf download' curl -qfsS --proto '=https' --max-time 30 --max-filesize 8388608 \
  https://registry.npmjs.org/picocolors/-/picocolors-1.1.1.tgz -o "$work/leaf.tgz"
python3 -B scripts/rehearse.py --binary "$binary" --archive "$work/leaf.tgz" 2>/dev/null ||
  abort_stage 'local publication rehearsal' "$?"
capture "semver" "semver.json" scripts/semver_oracle.py --binary "$binary"
same "semver" "oracle/semver.json" "semver.json"
capture "docker" "docker.json" scripts/semver_oracle.py --docker --binary "$binary"
same "docker" "oracle/docker.json" "docker.json"
for fixture in groups templates presets sources ecosystems monorepos; do
  args=()
  if [[ "$fixture" != groups ]]; then args+=("--$fixture"); fi
  capture "$fixture" "$fixture.capture.json" scripts/groups_oracle.py "$work" "${args[@]}"
  python3 -B scripts/compare.py "fixtures/oracle/$fixture.snapshot.json" "$work/$fixture.capture.json" --binary "$binary" 2>/dev/null ||
    abort_stage "$fixture plan comparison" "$?"
done
quiet 'identity capture' python3 -B scripts/identity_oracle.py "$work" "$work"
for fixture in identity slug slug-manager; do
  same "$fixture" "oracle/$fixture.reference.json" "$fixture.capture.json"
  python3 -B scripts/compare.py "fixtures/oracle/$fixture.snapshot.json" "$work/$fixture.capture.json" --binary "$binary" 2>/dev/null ||
    abort_stage "$fixture plan comparison" "$?"
done
capture "mixed.edits" "mixed.edits.json" scripts/edit_oracle.py --capture "$work"
same "mixed.edits" "edits/mixed.reference.json" "mixed.edits.json"
capture "cargo-ranges" "cargo-ranges.capture.json" scripts/cargo_oracle.py --capture "$work"
same "cargo-ranges" "cargo-ranges/self.reference.json" "cargo-ranges.capture.json"
capture "recommended" "recommended.capture.json" scripts/presets_oracle.py --capture "$work"
same "recommended" "presets/recommended.reference.json" "recommended.capture.json"
capture "utc" "utc.capture.json" scripts/schedule_oracle.py --capture "$work"
same "utc" "schedules/utc.reference.json" "utc.capture.json"
capture "dep-types" "dep-types.capture.json" scripts/dep_types_oracle.py --capture "$work"
same "dep-types" "dep-types/npm.reference.json" "dep-types.capture.json"
capture "npm-ranges" "npm-ranges.capture.json" scripts/npm_ranges_oracle.py --capture "$work"
same "npm-ranges" "npm-ranges/selection.reference.json" "npm-ranges.capture.json"
# Independent comparisons all consume verified inputs. Keep collecting
# failures after a mismatch. Never use output from a failed comparison.
failed=()
# Only the trusted Python drivers produce public success metrics. On
# failure omit both output streams, identify the driver and retain status.
report_stage() {
  local script=$1 output status
  shift
  if output=$(python3 -B "$script" "$@" 2>/dev/null); then
    if [[ -n $output ]]; then printf '%s\n' "$output"; fi
  else
    status=$?
    # Reconstruct an allowlisted numeric location. Never forward a failed
    # tool's output, even if the first line looks like a valid diagnostic.
    if [[ $output =~ ^(dockerfile_oracle|terraform_types_oracle|empty_groups_oracle|ecosystem_literal_more_oracle)\.py:\ phase\ ([0-9]{1,3})\ case\ ([0-9]{1,3})$ ]] &&
       [[ ${script##*/} == "${BASH_REMATCH[1]}.py" ]]; then
      printf '%s: phase %s case %s\n' "${script##*/}" "${BASH_REMATCH[2]}" "${BASH_REMATCH[3]}" >&2
    fi
    # public_replay emits a bounded machine-readable result even when one
    # substage fails. Ask its trusted strict parser to reconstruct only
    # known stage IDs and numeric exit/signal/timeout classifications.
    if [[ ${script##*/} == public_replay.py && $status == 1 && ${#output} -le 32768 ]]; then
      local summary line
      local -a safe_replay=()
      if summary=$(python3 -I -B "$script" --failure-summary <<<"$output" 2>/dev/null); then
        while IFS= read -r line; do
          if [[ $line =~ ^([1-9][0-9]{0,2})\ ([a-z0-9_]{1,32})\ (exit|signal|timeout|driver)\ ([1-9][0-9]{0,2})$ ]]; then
            safe_replay+=("public_replay.py: stage ${BASH_REMATCH[1]} ${BASH_REMATCH[2]} ${BASH_REMATCH[3]} ${BASH_REMATCH[4]}")
          else
            safe_replay=()
            break
          fi
        done <<<"$summary"
        for line in "${safe_replay[@]}"; do printf '%s\n' "$line" >&2; done
      fi
    fi
    printf '%s\n' "${script##*/}"
    return "$status"
  fi
}
compare_stage() {
  local script=$1
  shift
  local label=${script##*/}
  local status=0
  report_stage "$script" "$@" || status=$?
  if (( status != 0 )); then
    printf 'Reference comparison failed: %s (exit %d)\n' "$label" "$status" >&2
    failed+=("$label")
  fi
}
compare_stage scripts/edit_oracle.py --reference "$work/mixed.edits.json" --binary "$binary"
compare_stage scripts/cargo_oracle.py --reference "$work/cargo-ranges.capture.json" --binary "$binary"
compare_stage scripts/exact_versioning_oracle.py "$work" --binary "$binary"
compare_stage scripts/same_major_oracle.py "$work" --binary "$binary"
compare_stage scripts/ecosystem_literal_oracle.py "$work" --binary "$binary"
compare_stage scripts/ecosystem_literal_more_oracle.py "$work" --binary "$binary"
compare_stage scripts/github_release_literal_native.py --binary "$binary"
compare_stage scripts/node_literal_index_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/actions_runtime_pages_native.py --binary "$binary"
compare_stage scripts/asdf_mixed_releases_native.py --include-subsets --binary "$binary"
compare_stage scripts/pypi_project_native.py --include-multiple --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_poetry_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_pep723_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_setup_cfg_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_pip_setup_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_homeassistant_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_homeassistant_root_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/pypi_homeassistant_layout_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --owners --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --scoped --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --ranges --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --optional --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --deno --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --multi --reference-root "$work" --binary "$binary"
compare_stage scripts/npm_packument_native.py --aliases --reference-root "$work" --binary "$binary"
compare_stage scripts/crate_sparse_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/html_cdnjs_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/helm_index_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/hex_public_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/galaxy_role_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/maven_literal_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/packagist_p2_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/rubygems_literal_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/puppet_forge_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/jenkins_plugins_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/dotnet_sdk_index_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/nuget_v3_registration_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/nuget_v3_registration_native.py --owners paket-cake --reference-root "$work" --binary "$binary"
compare_stage scripts/fvm_linux_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/ruby_version_index_native.py --reference-root "$work" --binary "$binary"
compare_stage scripts/coordinate_width_oracle.py "$work" --binary "$binary"
compare_stage scripts/literal_manager_profiles_oracle.py "$work" --binary "$binary"
compare_stage scripts/elm_manifest_oracle.py "$work" --binary "$binary"
compare_stage scripts/hex_literal_oracle.py "$work" --binary "$binary"
compare_stage scripts/julia_identity_reference.py "$work"
compare_stage scripts/julia_review_oracle.py "$work" --binary "$binary"
compare_stage scripts/pvp_cabal_native_oracle.py "$work" --binary "$binary"
compare_stage scripts/conan_registry_review_oracle.py "$work" --binary "$binary"
compare_stage scripts/rust_toolchain_channel_native_oracle.py "$work" --binary "$binary"
compare_stage scripts/eks_addon_native_oracle.py "$work" --binary "$binary"
compare_stage scripts/elm_graph_oracle.py "$work" --binary "$binary"
compare_stage scripts/swift_exact_pin_oracle.py "$work" --binary "$binary"
compare_stage scripts/swift_versioning_reference.py "$work" --legacy-binary "$binary"
compare_stage scripts/conan_identity_reference.py "$work"
compare_stage scripts/unity_editor_oracle.py "$work" --binary "$binary"
compare_stage scripts/github_actions_floating_oracle.py "$work" --binary "$binary"
compare_stage scripts/cargo_inheritance_oracle.py "$work" --binary "$binary"
compare_stage scripts/cargo_types_oracle.py "$work" --binary "$binary"
compare_stage scripts/json_types_oracle.py "$work" --binary "$binary"
compare_stage scripts/terraform_types_oracle.py "$work" --binary "$binary"
compare_stage scripts/xml_types_oracle.py "$work" --binary "$binary"
compare_stage scripts/python_types_oracle.py "$work" --binary "$binary"
if [[ $# -ge 2 ]]; then
  compare_stage scripts/group_benchmark.py "$work" --binary "$2" --runs 20 --check-rss-kib 65536 --max-upstream-percent 25
  compare_stage scripts/group_benchmark.py "$work" --binary "$2" --dense --runs 4 --check-rss-kib 65536 --max-upstream-percent 25
fi
compare_stage scripts/presets_oracle.py --reference "$work/recommended.capture.json" --binary "$binary"
compare_stage scripts/helm_oracle.py "$work" --binary "$binary"
# Optional pinned Helm runtime needs both provisioned inputs and the isolated
# kernel harness. Do not fall back to a live registry or relaxed isolation.
if [[ -n ${RENOVO_HELM_REFERENCE_ARCHIVE:-}${RENOVO_HELM_REFERENCE_NODE:-} ]]; then
  if [[ -z ${RENOVO_HELM_REFERENCE_ARCHIVE:-} || -z ${RENOVO_HELM_REFERENCE_NODE:-} ]]; then
    printf 'Incomplete fixed Helm reference tool inputs\n' >&2
    exit 1
  fi
  compare_stage scripts/helm_runtime_reference.py --archive "$RENOVO_HELM_REFERENCE_ARCHIVE" --node "$RENOVO_HELM_REFERENCE_NODE" --binary "$binary"
  compare_stage scripts/helm_https_mirror_reference.py --archive "$RENOVO_HELM_REFERENCE_ARCHIVE" --node "$RENOVO_HELM_REFERENCE_NODE" --binary "$binary" --review-binary "$binary"
fi
compare_stage scripts/schedule_oracle.py --reference "$work/utc.capture.json" --binary "$binary"
compare_stage scripts/gomod_oracle.py "$work" --binary "$binary"
compare_stage scripts/go_directive_native_oracle.py "$work" --binary "$binary"
compare_stage scripts/gitlab_component_native_oracle.py "$work" --binary "$binary"
compare_stage scripts/typst_coerced_native_oracle.py "$work" --binary "$binary"
compare_stage scripts/gomod_types_oracle.py "$work" --binary "$binary"
compare_stage scripts/ruby_oracle.py "$work" --binary "$binary"
compare_stage scripts/dep_types_oracle.py --reference "$work/dep-types.capture.json" --binary "$binary"
compare_stage scripts/npm_ranges_oracle.py --reference "$work/npm-ranges.capture.json" --binary "$binary"
compare_stage scripts/npm_ranges_oracle.py --reference "$work/npm-ranges.capture.json" --binary "$binary" --mode bump
compare_stage scripts/policy_projection.py "$work" --binary "$binary"
compare_stage scripts/digest_oracle.py "$work" --binary "$binary"
compare_stage scripts/pnpm_oracle.py --binary "$binary" --workspace-review
compare_stage scripts/extra_schedule_oracle.py "$work" --binary "$binary"
compare_stage scripts/fixed_zone_oracle.py "$work" --binary "$binary"
compare_stage scripts/fixed_zone_oracle.py "$work" --binary "$binary" --regional
compare_stage scripts/docker_calendar_oracle.py "$work" --binary "$binary"
compare_stage scripts/age_migration_oracle.py "$work" --binary "$binary"
compare_stage scripts/npm_timestamp_matrix.py "$work" --binary "$binary"
compare_stage scripts/pnpm_age_oracle.py "$work" --binary "$binary"
compare_stage scripts/peer_oracle.py "$work" --binary "$binary"
compare_stage scripts/maintenance_oracle.py "$work" --binary "$binary"
compare_stage scripts/maintenance_targets_oracle.py "$work" --binary "$binary"
compare_stage scripts/yarn_oracle.py --binary "$binary" --root "$work"
compare_stage scripts/yarn_dedupe_oracle.py "$work" --binary "$binary"
compare_stage scripts/monorepo_catalog_oracle.py "$work" --binary "$binary"
compare_stage scripts/ecosystem_groups_oracle.py "$work" --binary "$binary"
compare_stage scripts/group_catalog_oracle.py "$work" --binary "$binary"
compare_stage scripts/bun_oracle.py --binary "$binary" --root "$work"
compare_stage scripts/recommended_groups_oracle.py "$work" --binary "$binary"
compare_stage scripts/group_case_oracle.py "$work" --binary "$binary"
compare_stage scripts/dep_presets_oracle.py "$work" --binary "$binary"
compare_stage scripts/npm_alias_oracle.py "$work" --binary "$binary"
compare_stage scripts/package_manager_oracle.py "$work" --binary "$binary"
compare_stage scripts/actions_docker_oracle.py "$work" --binary "$binary"
compare_stage scripts/actions_manifest_oracle.py "$work" --binary "$binary"
compare_stage scripts/actions_services_oracle.py "$work" --binary "$binary"
compare_stage scripts/actions_pnpm_oracle.py "$work" --binary "$binary"
compare_stage scripts/actions_runtime_oracle.py "$work" --binary "$binary"
compare_stage scripts/actions_lts_oracle.py "$work" --binary "$binary"
compare_stage scripts/jsonata_records_oracle.py "$work" --binary "$binary"
compare_stage scripts/dockerfile_oracle.py "$work" --binary "$binary"
compare_stage scripts/docker_compose_oracle.py "$work" --binary "$binary"
compare_stage scripts/dashboard_oracle.py "$work" --binary "$binary"
compare_stage scripts/group_merge_oracle.py "$work" --binary "$binary"
compare_stage scripts/npm_replacement_preview_oracle.py "$work" --binary "$binary"
compare_stage scripts/recursive_oracle.py "$work" --binary "$binary"
compare_stage scripts/custom_regex_combination_native_oracle.py --binary "$binary"
compare_stage scripts/custom_jsonata_index_native_oracle.py --binary "$binary"
compare_stage scripts/custom_jsonata_jsonc_native_oracle.py --binary "$binary"
compare_stage scripts/gitlab_coerced_native_oracle.py --binary "$binary"
compare_stage scripts/cpan_perl_native_oracle.py --binary "$binary"
compare_stage scripts/matcher_oracle.py "$work" --binary "$binary"
compare_stage scripts/pip_hash_oracle.py --root "$work" --binary "$binary" --reviewed-local
compare_stage scripts/pip_hash_set_oracle.py --root "$work" --binary "$binary" --branch --stage-check --restore
# Frozen independent SDK capture only; no SDK provisioning or registry access.
compare_stage scripts/nuget_cpm_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_shared_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_shared_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_roster_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_roster_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_project_graph_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_project_graph_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_project_chain_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_project_chain_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_project_fanout_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_project_fanout_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_repository_native_candidate.py --binary "$binary" --object-format sha1
compare_stage scripts/nuget_cpm_repository_native_candidate.py --binary "$binary" --object-format sha256
compare_stage scripts/nuget_cpm_package_graph_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_cpm_package_graph_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/nuget_cpm_package_topology_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_cpm_package_topology_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/nuget_package_topology_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_package_topology_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/nuget_grouped_package_topology_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_grouped_package_topology_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/nuget_inherited_package_topology_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_inherited_package_topology_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_ordinary_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_ordinary_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_multilevel_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_multilevel_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_grouped_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_grouped_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_successive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_successive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_selective_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_selective_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_direct_only_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_direct_only_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_three_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_three_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_add_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_add_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_add_successive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_add_successive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_remove_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_remove_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_remove_successive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/go_mvs_fanout_remove_successive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only --topology
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only --topology
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only --grouped
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only --grouped
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only --overlap
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only --overlap
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only --split
compare_stage scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only --split
compare_stage scripts/nuget_cpm_project_package_topology_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_cpm_project_package_topology_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/nuget_cpm_grouped_package_topology_native_candidate.py --binary "$binary" --object-format sha1 --fixed-capture-only
compare_stage scripts/nuget_cpm_grouped_package_topology_native_candidate.py --binary "$binary" --object-format sha256 --fixed-capture-only
compare_stage scripts/gradle_oracle.py --root "$work" --binary "$binary" --reviewed-local
# Optional exact independently pinned Yarn standalone/Classic runtime gate.
# No implicit network fetch or relaxed kernel isolation: all three trusted
# local tool inputs are required together, otherwise a requested gate fails.
if [[ -n ${RENOVO_YARN_REFERENCE_ARCHIVES:-}${RENOVO_YARN_CLASSIC_ARCHIVE:-}${RENOVO_YARN_REFERENCE_NODE:-} ]]; then
  if [[ -z ${RENOVO_YARN_REFERENCE_ARCHIVES:-} || -z ${RENOVO_YARN_CLASSIC_ARCHIVE:-} || -z ${RENOVO_YARN_REFERENCE_NODE:-} ]]; then
    printf 'Incomplete fixed Yarn reference tool inputs\n' >&2
    exit 1
  fi
  compare_stage scripts/yarn_deduplicate_tool_reference.py "$work" --archives "$RENOVO_YARN_REFERENCE_ARCHIVES" --node "$RENOVO_YARN_REFERENCE_NODE" --binary "$binary"
  compare_stage scripts/yarn_classic_frozen_reference.py "$work" --archive "$RENOVO_YARN_CLASSIC_ARCHIVE" --node "$RENOVO_YARN_REFERENCE_NODE" --binary "$binary" --reviewed-local
fi
compare_stage scripts/maven_gradle_age_oracle.py "$work" --binary "$binary"
compare_stage scripts/maven_review_oracle.py "$work" --binary "$binary"
compare_stage scripts/gradle_release_flags_oracle.py "$work" --binary "$binary"
compare_stage scripts/gradle_review_oracle.py "$work" --binary "$binary"
compare_stage scripts/npm_graph_oracle.py --root "$work" --binary "$binary"
compare_stage scripts/preset_overrides_oracle.py "$work" --binary "$binary"
compare_stage scripts/npm_bump_oracle.py "$work" --binary "$binary"
compare_stage scripts/renovate_peer.py "$work" --binary "$binary"
compare_stage scripts/contract_acceptance.py --binary "$binary"
compare_stage scripts/npm_lock_oracle.py "$work" --binary "$binary"
compare_stage scripts/empty_groups_oracle.py "$work" --binary "$binary"
compare_stage scripts/best_practices_fixtures_oracle.py "$work" --binary "$binary"
if [[ -n ${3:-} ]]; then
  report_stage scripts/stage_public.py "$work/public" || {
    printf 'Public fixture staging failed (exit %d)\n' "$?" >&2
    exit 1
  }
  report_stage scripts/public_shadow_export.py "$work" "$work/public/npm" "$work/shadow" --binary "$binary" || {
    printf 'Public shadow export failed (exit %d)\n' "$?" >&2
    exit 1
  }
  compare_stage scripts/shadow.py "$work/shadow" --binary "$binary" --runs 3 \
    --max-rss-kib 65536 --max-median-ms 2000 --max-total-kib 196608 --observe-overlap-if-available
  compare_stage scripts/mixed_shadow.py "$work/shadow" --binary "$binary" --public-npm \
    --max-rss-kib 65536 --max-median-ms 2000 --max-total-kib 196608 --observe-overlap-if-available
  compare_stage scripts/manager_schedule_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/manager_age_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/best_practices_applicability.py "$work" "$work/public/corpus" --check-reference
  compare_stage scripts/node_locked_lts_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/pr_limits_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/best_practices_oracle.py "$work" --binary "$binary" --public "$work/public/corpus"
  compare_stage scripts/public_migration_inventory.py "$work/public" --root "$work" --binary "$binary"
  compare_stage scripts/pi_disabled_automerge.py "$work/public/corpus" --root "$work" --binary "$binary"
  compare_stage scripts/public_pi_digest.py "$work/public/corpus" --root "$work" --binary "$binary"
  compare_stage scripts/public_pnpm_age.py "$work" --binary "$binary"
  compare_stage scripts/public_pnpm_age_guards.py "$work/public/corpus" --root "$work" --binary "$binary"
  compare_stage scripts/root_lifecycle_policy_oracle.py "$work" --public "$work/public/corpus" --binary "$binary"
  compare_stage scripts/public_lifecycle_profile_oracle.py "$work" --public "$work/public/corpus" --binary "$binary"
  compare_stage scripts/public_commit_table_oracle.py "$work" --public "$work/public/corpus" --binary "$binary"
  compare_stage scripts/public_post_update_oracle.py "$work" --public "$work/public/corpus" --binary "$binary"
  compare_stage scripts/best_practices_composite_oracle.py "$work" "$work/public/corpus" --binary "$binary" --all-scopes
  compare_stage scripts/raw_pin_stage_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/maintenance_branch_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/replacement_stage_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/pi_action_stage_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/original_metadata_stage_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/ordinary_release_metadata_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/pi_package_manager_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/original_peer_engine_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/original_workflow_inventory_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  # Both native stages independently compare the same fixed actual source
  # capture. Retain the older raw source controls, and do not rerun the
  # expensive whole joint source capture separately for each stage.
  compare_stage scripts/original_joint_npm_native_oracle.py "$work" "$work/public/corpus" --binary "$binary"
  compare_stage scripts/original_source_utc_hour_lifecycle_oracle.py --binary "$binary"
  compare_stage scripts/original_source_auto_rebase_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_source_manual_rebase_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_source_stop_updating_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_source_internal_checks_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_app_internal_checks_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_source_priority_native_oracle.py --reference-root "$work" --priority-reference fixtures/original-complete-tree-source/branch-priority.reference.json --binary "$binary"
  compare_stage scripts/original_source_merge_intents_oracle.py --reference-root "$work" --binary "$binary"
  compare_stage scripts/original_all_app_closed_history_native_oracle.py --reference-root "$work" --history-reference fixtures/original-complete-tree-source/branch-history-all-app.reference.json --binary "$binary"
  compare_stage scripts/original_all_app_manual_stop_native_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/manual-stop-all-app.reference.json --binary "$binary"
  compare_stage scripts/original_advanced_dashboard_native_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/dashboard-advanced.reference.json --binary "$binary"
  compare_stage scripts/original_advanced_dashboard_refresh_native_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/dashboard-advanced-refresh.reference.json --binary "$binary"
  compare_stage scripts/original_source_branch_capacity_native_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/branch-capacity.reference.json --binary "$binary"
  compare_stage scripts/original_singleton_nodenv_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_pure_actions_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_mixed_pin_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_package_manager_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_regex_ordinary_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_mixed_app_node_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_remaining_ordinary_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_combined_ordinary_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_extension_history_lifecycle_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_combined_dashboard_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/dashboard-combined.reference.json --binary "$binary"
  compare_stage scripts/original_combined_auto_rebase_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_combined_dashboard_selection_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/dashboard-selection.reference.json --binary "$binary"
  compare_stage scripts/original_dashboard_categories_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/dashboard-categories.reference.json --binary "$binary"
  compare_stage scripts/original_combined_membership_transition_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_common_transition_quota_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_combined_utc_quota_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_combined_maintenance_facts_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/maintenance-combined.reference.json --binary "$binary"
  compare_stage scripts/original_combined_held_literal_facts_oracle.py --reference-root "$work" --source-reference fixtures/original-complete-tree-source/held-literal-combined.reference.json --binary "$binary"
  compare_stage scripts/original_combined_branch_presentation_native_oracle.py --reference-root "$work" --binary "$binary"
  compare_stage scripts/original_combined_pr_pure_sections_native_oracle.py --reference-root "$work" --binary "$binary"
  compare_stage scripts/original_source_dashboard_body_oracle.py --reference-root "$work" --source-reference --expected tests/support/original_source_dashboard_bodies.json --expected-sha 6c7ca0dc214a643e2fa5764a3568bafed29709e462c91eeb524ed010f5d0490d --binary "$binary"
  compare_stage scripts/original_source_dashboard_refresh_oracle.py --reference-root "$work" --source-reference --binary "$binary"
  compare_stage scripts/original_source_closed_history_oracle.py --reference-root "$work" --table fixtures/original-complete-tree-source/closed-history-presentations.reference.json --table-sha 222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3 --source-reference --binary "$binary"
  compare_stage scripts/original_complete_tree_full_fixture.py --tree-json fixtures/original-complete-tree.reference.json --public-root "$work/public/corpus"
  compare_stage scripts/original_eslint_historical_archive_reference.py --tree-json fixtures/original-complete-tree.reference.json --public-root "$work/public/corpus" --verify-captured fixtures/original-complete-tree-source/historical-eslint-compare-versions-archives.reference.json
  compare_stage scripts/original_current_pin_artifact_reference.py --source-fixture fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz --tree-fixture fixtures/original-complete-tree.reference.json --source-root "$work/public/corpus" --binary "$binary" --check-capture tests/support/original_current_pin_artifact.reference.json
  compare_stage scripts/public_replacements_oracle.py "$work" --public "$work/public/corpus" --binary "$binary"
  compare_stage scripts/public_abandonment_oracle.py "$work" --public "$work/public/corpus" --binary "$binary"
  compare_stage scripts/public_replay.py --binary "$binary" --actions-helper "$3" \
    --corpus "$work/public/corpus" --npm-corpus "$work/public/npm" --renovate-root "$work"
fi
if (( ${#failed[@]} )); then
  printf 'Failed reference comparisons: %s\n' "${failed[*]}" >&2
  exit 1
fi
