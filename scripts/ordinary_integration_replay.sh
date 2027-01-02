#!/bin/bash
# Explicit fixed ordinary comparison only; no required-gate replacement.
# Arguments: pinned reference root, fixed public fixture root, pinned Node,
# current ordinary binary, preceding freshly rebuilt exact-source binary,
# immutable candidate SHA, exclusive output directory, supplied-source fixture.
set -euo pipefail
test "$#" -eq 8
reference=$(realpath "$1")
public=$(realpath "$2")
node=$(realpath "$3")
binary=$(realpath "$4")
previous=$(realpath "$5")
expected="$6"
scratch=$(realpath "$7")
supplied=$(realpath "$8")
cd "$(dirname "$0")/.."
test "$(git rev-parse HEAD)" = "$expected"
test -z "$(git status --porcelain)"
export PATH="$(dirname "$node"):$PATH"
current_sha=$(sha256sum "$binary" | cut -d' ' -f1)
previous_sha=$(sha256sum "$previous" | cut -d' ' -f1)
printf '%s\n' "$current_sha" "$previous_sha"
run() { local label="$1"; shift; printf '=== %s\n' "$label"; python3 -B "$@" > "$scratch/ordinary-$label.log" 2>&1; }
run source-reference scripts/original_joint_npm_native_oracle.py "$reference" "$public" --binary "$binary" --legacy-node-binary "$previous"
run source-hour scripts/original_source_utc_hour_lifecycle_oracle.py --binary "$binary"
for x in auto_rebase manual_rebase stop_updating internal_checks dashboard_refresh; do
 run "source-${x//_/-}" "scripts/original_source_${x}_oracle.py" --reference-root "$reference" --source-reference --binary "$binary"
done
run source-closed-history scripts/original_source_closed_history_oracle.py --reference-root "$reference" --table fixtures/original-complete-tree-source/closed-history-presentations.reference.json --table-sha 222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3 --source-reference --binary "$binary"
run source-dashboard-body scripts/original_source_dashboard_body_oracle.py --reference-root "$reference" --source-reference --expected tests/support/original_source_dashboard_bodies.json --expected-sha 6c7ca0dc214a643e2fa5764a3568bafed29709e462c91eeb524ed010f5d0490d --binary "$binary"
run source-app-internal-checks scripts/original_app_internal_checks_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
args=(--reference-root "$reference" --tree-json fixtures/original-complete-tree.reference.json --public-root "$public" --supplied-source-json "$supplied")
fixtures=fixtures/original-complete-tree-source
run source-priority-reference scripts/original_source_priority_oracle.py "${args[@]}" --verify "$fixtures/branch-priority.reference.json"
run source-priority scripts/original_source_priority_native_oracle.py --reference-root "$reference" --priority-reference "$fixtures/branch-priority.reference.json" --binary "$binary"
run source-merge-intents scripts/original_source_merge_intents_oracle.py --reference-root "$reference" --binary "$binary"
run source-all-app-closed-reference scripts/original_all_app_closed_history_source_oracle.py "${args[@]}" --verify "$fixtures/branch-history-all-app.reference.json"
run source-all-app-closed scripts/original_all_app_closed_history_native_oracle.py --reference-root "$reference" --history-reference "$fixtures/branch-history-all-app.reference.json" --binary "$binary"
run source-all-app-manual-stop-reference scripts/original_all_app_manual_stop_source_oracle.py "${args[@]}" --verify "$fixtures/manual-stop-all-app.reference.json"
run source-all-app-manual-stop scripts/original_all_app_manual_stop_native_oracle.py --reference-root "$reference" --source-reference "$fixtures/manual-stop-all-app.reference.json" --binary "$binary"
run source-advanced-dashboard-reference scripts/original_advanced_dashboard_source_oracle.py "${args[@]}" --verify "$fixtures/dashboard-advanced.reference.json"
run source-advanced-dashboard scripts/original_advanced_dashboard_native_oracle.py --reference-root "$reference" --source-reference "$fixtures/dashboard-advanced.reference.json" --binary "$binary"
run source-advanced-refresh-reference scripts/original_advanced_dashboard_refresh_source_oracle.py --reference-root "$reference" --verify "$fixtures/dashboard-advanced-refresh.reference.json"
run source-advanced-refresh scripts/original_advanced_dashboard_refresh_native_oracle.py --reference-root "$reference" --source-reference "$fixtures/dashboard-advanced-refresh.reference.json" --binary "$binary"
run source-branch-capacity-reference scripts/original_source_branch_capacity_oracle.py "${args[@]}" --verify "$fixtures/branch-capacity.reference.json"
run source-branch-capacity scripts/original_source_branch_capacity_native_oracle.py --reference-root "$reference" --source-reference "$fixtures/branch-capacity.reference.json" --binary "$binary"
run singleton-nodenv scripts/original_singleton_nodenv_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run pure-actions scripts/original_pure_actions_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run mixed-pin scripts/original_mixed_pin_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run package-manager scripts/original_package_manager_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run regex-ordinary scripts/original_regex_ordinary_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run mixed-app-node scripts/original_mixed_app_node_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run remaining-ordinary scripts/original_remaining_ordinary_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run combined-ordinary scripts/original_combined_ordinary_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run extension-history scripts/original_extension_history_lifecycle_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run combined-dashboard-source scripts/original_combined_dashboard_oracle.py --reference-root "$reference" --source-output "$scratch/combined-dashboard.reference.json"
cmp "$scratch/combined-dashboard.reference.json" "$fixtures/dashboard-combined.reference.json"
run combined-dashboard scripts/original_combined_dashboard_oracle.py --reference-root "$reference" --source-reference "$fixtures/dashboard-combined.reference.json" --binary "$binary"
run combined-auto-rebase scripts/original_combined_auto_rebase_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run dashboard-selection-source scripts/original_combined_dashboard_selection_oracle.py --reference-root "$reference" --source-output "$scratch/dashboard-selection.reference.json"
cmp "$scratch/dashboard-selection.reference.json" "$fixtures/dashboard-selection.reference.json"
run dashboard-selection scripts/original_combined_dashboard_selection_oracle.py --reference-root "$reference" --source-reference "$fixtures/dashboard-selection.reference.json" --binary "$binary"
run dashboard-categories-source scripts/original_dashboard_categories_oracle.py --reference-root "$reference" --source-output "$scratch/dashboard-categories.reference.json"
cmp "$scratch/dashboard-categories.reference.json" "$fixtures/dashboard-categories.reference.json"
run dashboard-categories scripts/original_dashboard_categories_oracle.py --reference-root "$reference" --source-reference "$fixtures/dashboard-categories.reference.json" --binary "$binary"
run combined-membership-transition scripts/original_combined_membership_transition_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run common-transition-quota scripts/original_common_transition_quota_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run combined-utc-quota scripts/original_combined_utc_quota_oracle.py --reference-root "$reference" --source-reference --binary "$binary"
run combined-maintenance-source scripts/original_combined_maintenance_facts_oracle.py --reference-root "$reference" --source-output "$scratch/maintenance-combined.reference.json"
cmp "$scratch/maintenance-combined.reference.json" "$fixtures/maintenance-combined.reference.json"
run combined-maintenance scripts/original_combined_maintenance_facts_oracle.py --reference-root "$reference" --source-reference "$fixtures/maintenance-combined.reference.json" --binary "$binary"
run held-literal-source scripts/original_combined_held_literal_facts_oracle.py "${args[@]}" --source-output "$scratch/held-literal-combined.reference.json"
cmp "$scratch/held-literal-combined.reference.json" "$fixtures/held-literal-combined.reference.json"
run held-literal scripts/original_combined_held_literal_facts_oracle.py --reference-root "$reference" --source-reference "$fixtures/held-literal-combined.reference.json" --binary "$binary"
run combined-branch-presentation-source scripts/original_combined_branch_presentation_oracle.py "${args[@]}" --verify "$fixtures/combined-branch-presentation.reference.json"
run combined-branch-presentation scripts/original_combined_branch_presentation_native_oracle.py --reference-root "$reference" --binary "$binary"
run combined-pr-pure-sections-source scripts/original_combined_pr_pure_sections_oracle.py "${args[@]}" --verify "$fixtures/combined-pr-pure-sections.reference.json.gz"
run combined-pr-pure-sections scripts/original_combined_pr_pure_sections_native_oracle.py --reference-root "$reference" --binary "$binary"
run github-release scripts/github_release_literal_native.py --binary "$binary" --legacy-binary "$previous"
run node-literal-index scripts/node_literal_index_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run actions-runtime-source scripts/actions_runtime_pages_source.py --reference-root "$reference" --node "$node" --verify fixtures/actions-runtime-pages.reference.json
run actions-runtime scripts/actions_runtime_pages_native.py --binary "$binary" --legacy-binary "$previous"
run asdf-mixed-source scripts/asdf_mixed_releases_source.py --reference-root "$reference" --node "$node" --verify fixtures/asdf-mixed-releases.reference.json
run asdf-subset-source scripts/asdf_mixed_releases_source.py --subsets --reference-root "$reference" --node "$node" --verify fixtures/asdf-release-subsets.reference.json
run asdf-subset scripts/asdf_mixed_releases_native.py --include-subsets --binary "$binary" --legacy-binary "$previous"
run pypi-project-source scripts/pypi_project_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-project.reference.json
run pypi-project-multiple-source scripts/pypi_project_source.py --multiple --reference-root "$reference" --node "$node" --verify fixtures/pypi-project-multiple.reference.json
run pypi-project-multiple scripts/pypi_project_native.py --include-multiple --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-poetry-source scripts/pypi_poetry_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-poetry.reference.json
run pypi-poetry scripts/pypi_poetry_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-pep723-source scripts/pypi_pep723_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-pep723.reference.json
run pypi-pep723 scripts/pypi_pep723_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-setup-cfg-source scripts/pypi_setup_cfg_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-setup-cfg.reference.json
run pypi-setup-cfg scripts/pypi_setup_cfg_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-pip-setup-source scripts/pypi_pip_setup_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-pip-setup.reference.json
run pypi-pip-setup scripts/pypi_pip_setup_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-homeassistant-source scripts/pypi_homeassistant_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-homeassistant.reference.json
run pypi-homeassistant scripts/pypi_homeassistant_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-homeassistant-root-source scripts/pypi_homeassistant_root_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-homeassistant-root-controls.reference.json
run pypi-homeassistant-root scripts/pypi_homeassistant_root_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run pypi-homeassistant-layout-source scripts/pypi_homeassistant_layout_source.py --reference-root "$reference" --node "$node" --verify fixtures/pypi-homeassistant-layout.reference.json
run pypi-homeassistant-layout scripts/pypi_homeassistant_layout_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run npm-packument-source scripts/npm_packument_source.py --reference-root "$reference" --node "$node" --verify fixtures/npm-packument.reference.json
run npm-packument scripts/npm_packument_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
for profile in owners scoped ranges optional deno multi aliases; do
 run "npm-packument-$profile-source" scripts/npm_packument_source.py "--$profile" --reference-root "$reference" --node "$node" --verify "fixtures/npm-packument-$profile.reference.json"
 run "npm-packument-$profile" scripts/npm_packument_native.py "--$profile" --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
done
run crate-sparse-source scripts/crate_sparse_source.py --reference-root "$reference" --node "$node" --verify fixtures/crate-sparse.reference.json
run crate-sparse scripts/crate_sparse_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run html-cdnjs-source scripts/html_cdnjs_source.py --reference-root "$reference" --node "$node" --verify fixtures/html-cdnjs.reference.json
run html-cdnjs scripts/html_cdnjs_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run helm-index-source scripts/helm_index_source.py --reference-root "$reference" --node "$node" --verify fixtures/helm-index.reference.json
run helm-index scripts/helm_index_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run hex-public-source scripts/hex_public_source.py --reference-root "$reference" --node "$node" --verify fixtures/hex-public.reference.json
run hex-public scripts/hex_public_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run galaxy-role-source scripts/galaxy_role_source.py --reference-root "$reference" --node "$node" --verify fixtures/galaxy-role.reference.json
run galaxy-role scripts/galaxy_role_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run maven-literal-source scripts/maven_literal_source.py --reference-root "$reference" --node "$node" --verify fixtures/maven-literal.reference.json
run maven-literal scripts/maven_literal_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run galaxy-collection-page-source scripts/galaxy_collection_page_source.py --reference-root "$reference" --node "$node" --verify fixtures/galaxy-collection-page.reference.json
run packagist-p2-source scripts/packagist_p2_source.py --reference-root "$reference" --node "$node" --verify fixtures/packagist-p2.reference.json
run packagist-p2 scripts/packagist_p2_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run rubygems-literal-source scripts/rubygems_literal_source.py --reference-root "$reference" --node "$node" --verify fixtures/rubygems-literal.reference.json
run rubygems-literal scripts/rubygems_literal_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run puppet-forge-source scripts/puppet_forge_source.py --reference-root "$reference" --node "$node" --verify fixtures/puppet-forge.reference.json
run puppet-forge scripts/puppet_forge_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run jenkins-plugins-source scripts/jenkins_plugins_source.py --reference-root "$reference" --node "$node" --verify fixtures/jenkins-plugins.reference.json
run jenkins-plugins scripts/jenkins_plugins_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run dotnet-sdk-index-source scripts/dotnet_sdk_index_source.py --reference-root "$reference" --node "$node" --verify fixtures/dotnet-sdk-index.reference.json
run dotnet-sdk-index scripts/dotnet_sdk_index_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run nuget-v3-registration-source scripts/nuget_v3_registration_source.py --reference-root "$reference" --node "$node" --verify fixtures/nuget-v3-registration.reference.json
run nuget-v3-registration scripts/nuget_v3_registration_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run nuget-paket-cake-source scripts/nuget_v3_registration_source.py --owners paket-cake --reference-root "$reference" --node "$node" --verify fixtures/nuget-paket-cake.reference.json
run nuget-paket-cake scripts/nuget_v3_registration_native.py --owners paket-cake --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run fvm-linux-source scripts/fvm_linux_source.py --reference-root "$reference" --node "$node" --verify fixtures/fvm-linux.reference.json
run fvm-linux scripts/fvm_linux_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run ruby-version-index-source scripts/ruby_version_index_source.py --reference-root "$reference" --node "$node" --verify fixtures/ruby-version-index.reference.json
run ruby-version-index scripts/ruby_version_index_native.py --reference-root "$reference" --binary "$binary" --legacy-binary "$previous"
run custom-regex-combination-source scripts/custom_regex_combination_source_oracle.py --reference-root "$reference" --verify fixtures/custom-regex-combination.reference.json
run custom-regex-combination scripts/custom_regex_combination_native_oracle.py --binary "$binary"
run custom-jsonata-index-source scripts/custom_jsonata_index_source_oracle.py --reference-root "$reference" --verify fixtures/custom-jsonata-index.reference.json
run custom-jsonata-index scripts/custom_jsonata_index_native_oracle.py --binary "$binary"
run custom-jsonata-jsonc-source scripts/custom_jsonata_jsonc_source_oracle.py --reference-root "$reference" --verify fixtures/custom-jsonata-jsonc.reference.json
run custom-jsonata-jsonc scripts/custom_jsonata_jsonc_native_oracle.py --binary "$binary"
run gitlab-coerced-source scripts/gitlab_coerced_source_oracle.py --reference-root "$reference" --verify fixtures/gitlab-coerced.reference.json
run gitlab-coerced scripts/gitlab_coerced_native_oracle.py --binary "$binary"
run cpan-perl-source scripts/cpan_perl_source_oracle.py --reference-root "$reference" --verify fixtures/cpan-perl.reference.json
run cpan-perl scripts/cpan_perl_native_oracle.py --binary "$binary"
for format in sha1 sha256; do
 run "cpm-$format" scripts/nuget_cpm_native_candidate.py --binary "$binary" --object-format "$format"
 for scope in shared roster project_graph project_chain project_fanout repository; do
  run "cpm-${scope//_/-}-$format" "scripts/nuget_cpm_${scope}_native_candidate.py" --binary "$binary" --object-format "$format"
 done
 for scope in package_graph package_topology project_package_topology grouped_package_topology; do
  run "cpm-${scope//_/-}-$format" "scripts/nuget_cpm_${scope}_native_candidate.py" --binary "$binary" --object-format "$format" --fixed-capture-only
 done
 run "non-cpm-package-topology-$format" scripts/nuget_package_topology_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "non-cpm-grouped-package-topology-$format" scripts/nuget_grouped_package_topology_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "non-cpm-static-package-topology-$format" scripts/nuget_inherited_package_topology_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-$format" scripts/go_mvs_ordinary_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-multilevel-$format" scripts/go_mvs_multilevel_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-grouped-$format" scripts/go_mvs_grouped_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-$format" scripts/go_mvs_fanout_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-successive-$format" scripts/go_mvs_fanout_successive_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-selective-$format" scripts/go_mvs_fanout_selective_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-direct-only-$format" scripts/go_mvs_fanout_direct_only_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-three-$format" scripts/go_mvs_fanout_three_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-add-$format" scripts/go_mvs_fanout_add_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-add-successive-$format" scripts/go_mvs_fanout_add_successive_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-remove-$format" scripts/go_mvs_fanout_remove_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "go-mvs-fanout-remove-successive-$format" scripts/go_mvs_fanout_remove_successive_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 run "cargo-transitive-$format" scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only
 for scope in topology grouped overlap split; do
  run "cargo-$scope-$format" scripts/cargo_transitive_native_candidate.py --binary "$binary" --object-format "$format" --fixed-capture-only "--$scope"
 done
done
test "$(sha256sum "$binary" | cut -d' ' -f1)" = "$current_sha"
test "$(sha256sum "$previous" | cut -d' ' -f1)" = "$previous_sha"
printf 'PASS fixed ordinary comparisons, new and preceding freshly rebuilt source binary digests unchanged: %s %s\n' "$current_sha" "$previous_sha"
