#!/usr/bin/env bash
# Trusted reference preparation only. Run on a disposable machine without credentials.
set -euo pipefail
binary=${1:-target/release/renovo}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
(
  set -eu
  cd "$work"
  rev=f9ee0f07010bbb1d12c10a3119d24c4d916ff114
  curl -fsSL "https://codeload.github.com/renovatebot/renovate/tar.gz/$rev" -o renovate.tgz
  echo 'bef5ec52209c2b47529063225aa64fb77cc768d61cc178d301be64a952a3556f  renovate.tgz' | sha256sum -c -
  tar -xzf renovate.tgz --strip-components=1
  pnpm install --prod --no-optional --frozen-lockfile --ignore-scripts
  curl -fsSL https://registry.npmjs.org/emojibase-data/-/emojibase-data-17.0.0.tgz -o emoji.tgz
  test "$(openssl dgst -sha512 -binary emoji.tgz | openssl base64 -A)" = 'Yvgb5AWoHViHV/gq1qr5ZAarcBip+B27/ZLRsUJkbgAEaLlZ/fof9g882LTpmEpyhBNEC0m2SEmItljHsTygjA=='
  mkdir -p node_modules/emojibase-data
  tar -xzf emoji.tgz --strip-components=1 -C node_modules/emojibase-data package/en/shortcodes/github.json
  node tools/generate-imports.mjs
)
# Check the public fixture as opaque bytes. Never install or unpack this archive.
curl -qfsS --proto '=https' --max-time 30 --max-filesize 8388608 \
  https://registry.npmjs.org/picocolors/-/picocolors-1.1.1.tgz -o "$work/leaf.tgz"
python3 -B scripts/rehearse.py --binary "$binary" --archive "$work/leaf.tgz"
python3 -B scripts/semver_oracle.py --binary "$binary" > "$work/semver.json"
cmp fixtures/oracle/semver.json "$work/semver.json"
python3 -B scripts/semver_oracle.py --docker --binary "$binary" > "$work/docker.json"
cmp fixtures/oracle/docker.json "$work/docker.json"
for fixture in groups templates presets sources ecosystems monorepos; do
  args=()
  if [[ "$fixture" != groups ]]; then args+=("--$fixture"); fi
  python3 -B scripts/groups_oracle.py "$work" "${args[@]}" > "$work/$fixture.capture.json"
  python3 -B scripts/compare.py "fixtures/oracle/$fixture.snapshot.json" "$work/$fixture.capture.json" --binary "$binary"
done
python3 -B scripts/identity_oracle.py "$work" "$work"
for fixture in identity slug slug-manager; do
  cmp "fixtures/oracle/$fixture.reference.json" "$work/$fixture.capture.json"
  python3 -B scripts/compare.py "fixtures/oracle/$fixture.snapshot.json" "$work/$fixture.capture.json" --binary "$binary"
done
python3 -B scripts/edit_oracle.py --capture "$work" > "$work/mixed.edits.json"
cmp fixtures/edits/mixed.reference.json "$work/mixed.edits.json"
python3 -B scripts/cargo_oracle.py --capture "$work" > "$work/cargo-ranges.capture.json"
cmp fixtures/cargo-ranges/self.reference.json "$work/cargo-ranges.capture.json"
python3 -B scripts/presets_oracle.py --capture "$work" > "$work/recommended.capture.json"
cmp fixtures/presets/recommended.reference.json "$work/recommended.capture.json"
python3 -B scripts/schedule_oracle.py --capture "$work" > "$work/utc.capture.json"
cmp fixtures/schedules/utc.reference.json "$work/utc.capture.json"
python3 -B scripts/dep_types_oracle.py --capture "$work" > "$work/dep-types.capture.json"
cmp fixtures/dep-types/npm.reference.json "$work/dep-types.capture.json"
python3 -B scripts/npm_ranges_oracle.py --capture "$work" > "$work/npm-ranges.capture.json"
cmp fixtures/npm-ranges/selection.reference.json "$work/npm-ranges.capture.json"
# Independent comparisons all consume verified inputs. Keep collecting
# failures after a mismatch. Never use output from a failed comparison.
failed=()
compare_stage() {
  local script=$1
  shift
  local label=${script##*/}
  local status=0
  python3 -B "$script" "$@" 2>/dev/null || status=$?
  if (( status != 0 )); then
    printf 'Reference comparison failed: %s (exit %d)\n' "$label" "$status" >&2
    failed+=("$label")
  fi
}
compare_stage scripts/edit_oracle.py --reference "$work/mixed.edits.json" --binary "$binary"
compare_stage scripts/cargo_oracle.py --reference "$work/cargo-ranges.capture.json" --binary "$binary"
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
compare_stage scripts/schedule_oracle.py --reference "$work/utc.capture.json" --binary "$binary"
compare_stage scripts/gomod_oracle.py "$work" --binary "$binary"
compare_stage scripts/gomod_types_oracle.py "$work" --binary "$binary"
compare_stage scripts/ruby_oracle.py "$work" --binary "$binary"
compare_stage scripts/dep_types_oracle.py --reference "$work/dep-types.capture.json" --binary "$binary"
compare_stage scripts/npm_ranges_oracle.py --reference "$work/npm-ranges.capture.json" --binary "$binary"
compare_stage scripts/npm_ranges_oracle.py --reference "$work/npm-ranges.capture.json" --binary "$binary" --mode bump
compare_stage scripts/policy_projection.py "$work" --binary "$binary"
compare_stage scripts/digest_oracle.py "$work" --binary "$binary"
compare_stage scripts/pnpm_oracle.py --binary "$binary"
compare_stage scripts/extra_schedule_oracle.py "$work" --binary "$binary"
compare_stage scripts/fixed_zone_oracle.py "$work" --binary "$binary"
compare_stage scripts/fixed_zone_oracle.py "$work" --binary "$binary" --regional
compare_stage scripts/docker_calendar_oracle.py "$work" --binary "$binary"
compare_stage scripts/age_migration_oracle.py "$work" --binary "$binary"
compare_stage scripts/peer_oracle.py "$work" --binary "$binary"
compare_stage scripts/maintenance_oracle.py "$work" --binary "$binary"
compare_stage scripts/maintenance_targets_oracle.py "$work" --binary "$binary"
compare_stage scripts/yarn_oracle.py --binary "$binary" --root "$work"
compare_stage scripts/monorepo_catalog_oracle.py "$work" --binary "$binary"
compare_stage scripts/ecosystem_groups_oracle.py "$work" --binary "$binary"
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
compare_stage scripts/recursive_oracle.py "$work" --binary "$binary"
compare_stage scripts/matcher_oracle.py "$work" --binary "$binary"
compare_stage scripts/pip_hash_oracle.py --root "$work" --binary "$binary"
compare_stage scripts/gradle_oracle.py --root "$work" --binary "$binary"
compare_stage scripts/npm_graph_oracle.py --root "$work" --binary "$binary"
compare_stage scripts/preset_overrides_oracle.py "$work" --binary "$binary"
compare_stage scripts/npm_bump_oracle.py "$work" --binary "$binary"
compare_stage scripts/renovate_peer.py "$work" --binary "$binary"
compare_stage scripts/npm_lock_oracle.py "$work" --binary "$binary"
compare_stage scripts/empty_groups_oracle.py "$work" --binary "$binary"
compare_stage scripts/best_practices_fixtures_oracle.py "$work" --binary "$binary"
if [[ -n ${3:-} ]]; then
  python3 -B scripts/stage_public.py "$work/public"
  python3 -B scripts/public_shadow_export.py "$work" "$work/public/npm" "$work/shadow" --binary "$binary"
  compare_stage scripts/public_replay.py --binary "$binary" --actions-helper "$3" \
    --corpus "$work/public/corpus" --npm-corpus "$work/public/npm" --renovate-root "$work"
fi
if (( ${#failed[@]} )); then
  printf 'Failed reference comparisons: %s\n' "${failed[*]}" >&2
  exit 1
fi
