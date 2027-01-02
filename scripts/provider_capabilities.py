#!/usr/bin/env python3
"""Generate capability evidence for every identifier at the pinned Renovate revision.

This is a coverage ledger, not a success counter: rows describe the narrow
contract present in the tree. Unknown or unclassified behavior remains open.
"""
import argparse
from collections import defaultdict
import difflib
from pathlib import Path
import re
import sys

from provider_inventory import ROOT, SEPARATE, fixture_ids, upstream_ids

REPORT = ROOT / "docs" / "provider-capabilities.md"

# Only these explicitly reviewed public planning paths select their own
# fixed registry endpoint, and all still require an operator's exact permits.
PUBLIC = {
    "npm": {"npm"},
    "bun": {"npm"},
    "cargo": {"crate"},
    "bundler": {"rubygems"},
    "gomod": {"go", "golang-version"},
}

# Record an independently reviewable *narrower* lock contract, not a yes/no
# claim about complete lock generation. Runtime evidence is revision-bound.
LOCK = {
    "npm": ("lockfile.md", "npm offline worker, selected leaf and standalone lock-only local recovery, shared pnpm and closed Yarn dedupe local recovery; separate exact original-tree npm pin/historical local components; full original workers held"),
    "bun": ("bun-private-typed-verified.md", "prior graph/leaf profiles and actual fixed private-mirror paired/maintenance typed local lifecycle; general registry/remote held"),
    "cargo": ("cargo-topology-candidate.md", "offline Cargo worker, selected graph checks, reviewed default-caret lock-only and finite exact direct/transitive graph-preserving and topology-changing paired local lifecycle"),
    "bundler": ("lockfile.md", "offline Bundler worker and selected leaf checks"),
    "gomod": ("go-mvs-multilevel-candidate.md", "verified Go leaf and finite one/two-indirect ordinary minimum-version selection checksum history, exact local branch and receipt-bound recovery and stage observation; broader graphs, generic stage/restore and workspace held"),
    "haskell-cabal": ("pvp-cabal-reference.md", "reviewed single Cabal range widening; project/freeze companion holds; no solver"),
    "julia": ("julia-identity-reference.md", "reviewed default General exact preview; ordinary default lock/workspace holds; no Pkg solver"),
    "swift": ("swift-exact-pin.md", "read-only exact reviewed GitHub HTTPS pin pairs; range/registry/remote branch held"),
    "helmv3": ("helm-https-typed-local-design.md", "prior ordered HTTPS digest/archive receipt and actual frozen two-file typed local lifecycle; independent earlier solver, runtime/publication authority held"),
    "pep621": ("uv-leaf-lock-reference.md", "read-only relative-mirror pair and actual fixed private HTTPS synthetic solver plus typed local pair lifecycle; hosted namespace preflight remains failed; public registry/remote held"),
    "pip_requirements": ("lockfile.md", "reviewed legacy hash receipt local stage/recovery and closed multi-platform hash-set local branch; generic authority and general resolver held"),
    "terraform": ("providers.md", "reviewed filesystem-mirror h1 proposal, exact closed local branch, receipt-bound stage observation and recovery; generic stage/restore, registry and additional modules held"),
    "nuget": ("nuget-cpm-grouped-package-topology-candidate.md", "prior leaf/graph/shared/canonical and repository scopes, central and non-central finite graph transitions, combined one-edge ProjectReference, grouped central and noncentral direct updates; separate measured static inherited/custom lock topology; ambiguous resolver, multiple outgoing project edges and generic stage held"),
}

# The enum is deliberately small. Other pinned versioning modules require
# separate conformance evidence even where a provider parses similar strings.
VERSION_MODES = {
    "Semver": "semver",
    "Npm": "npm",
    "Node": "node-locked-pin",
    "Exact": "exact",
    "SameMajor": "same-major",
    "Helm": "helm",
    "Hashicorp": "hashicorp",
    "Nuget": "nuget",
    "Cargo": "cargo",
    "Ruby": "ruby",
    "Pep440": "pep440",
    "Maven": "maven",
    "Gradle": "gradle",
    "GithubActions": "github-actions",
    "Gomod": "gomod",
    "Composer": "composer",
    "BazelModule": "bazel-module",
    "Devbox": "devbox",
    "Elm": "elm",
    "Hex": "hex",
    "Loose": "loose",
    "SemverCoerced": "semver-coerced",
    "Perl": "perl",
    "Docker": "docker",
    "DockerRounded": "docker-rounded",
    "DockerCalendar": "docker-calendar",
}

VERSION_TESTS = {
    "semver": ("scripts/semver_oracle.py", "SemVer selection controls"),
    "exact": ("scripts/exact_versioning_oracle.py", "literal nonadvancing selection and incomplete catalogs"),
    "same-major": ("scripts/same_major_oracle.py", "canonical stable npm major-only selection; other coercions held"),
    "helm": ("scripts/ecosystem_literal_oracle.py", "canonical stable Helm chart literals only"),
    "hashicorp": ("scripts/ecosystem_literal_oracle.py", "canonical stable Terraform provider literals only"),
    "nuget": ("scripts/ecosystem_literal_oracle.py", "unlocked canonical bare NuGet lower-bound default; lock cases held"),
    "cargo": ("scripts/ecosystem_literal_more_oracle.py", "unlocked canonical root Cargo caret and exact literals"),
    "ruby": ("scripts/ecosystem_literal_more_oracle.py", "canonical stable exact Bundler declaration"),
    "pep440": ("scripts/ecosystem_literal_more_oracle.py", "canonical stable pip equality literal"),
    "maven": ("scripts/ecosystem_literal_more_oracle.py", "canonical stable Maven coordinate, observed one to three numeric components"),
    "gradle": ("scripts/ecosystem_literal_more_oracle.py", "canonical stable Gradle coordinate, observed one to three numeric components; ambiguous equal-tuple increase held"),
    "github-actions": ("scripts/ecosystem_literal_more_oracle.py", "canonical stable full/floating GitHub tag, observed fallback only; precision reduction held"),
    "gomod": ("scripts/ecosystem_literal_more_oracle.py", "explicit canonical Go module path-compatible tag"),
    "composer": ("scripts/literal_manager_profiles_oracle.py", "unlocked canonical Packagist literal/caret manifest projection"),
    "bazel-module": ("scripts/literal_manager_profiles_oracle.py", "canonical stable BCR module label; custom registry held"),
    "devbox": ("scripts/literal_manager_profiles_oracle.py", "canonical stable generic package; explicit tool-specific overrides held"),
    "elm": ("scripts/elm_manifest_oracle.py", "actual Elm compiler and package identity; canonical stable literal selection, application graph writes held"),
    "hex": ("scripts/hex_literal_oracle.py", "unlocked canonical exact Mix and Rebar declarations; observed equality replacement; ranges and aliases held"),
    "npm": ("scripts/npm_ranges_oracle.py", "stable/literal and range projection controls"),
    "docker": ("scripts/docker_calendar_oracle.py", "tag ordering and planner controls"),
    "loose": ("src/planner/versioning.rs", "restricted numeric pins; matching precision"),
    "semver-coerced": ("scripts/gitlab_coerced_source_oracle.py", "explicit stable numeric GitLab repository include tags; exact observed labels, aliases held"),
    "perl": ("scripts/cpan_perl_source_oracle.py", "explicit stable quoted CPAN module decimal and dotted labels; exact observed rank, aliases held"),
}

PLATFORMS = {
    "github": ("github-replay.json", "read-only reconciliation; separately approved stage/draft"),
    "gitlab": ("gitlab-replay.json", "offline reconciliation and approved read-only status"),
    "bitbucket-server": ("bitbucket-server-replay.json", "offline reconciliation"),
    "bitbucket": ("bitbucket-replay.json", "offline reconciliation"),
    "gitea": ("gitea-replay.json", "offline reconciliation"),
    "forgejo": ("forgejo-replay.json", "offline reconciliation"),
    "azure": ("azure-replay.json", "offline reconciliation"),
    "codecommit": ("codecommit-replay.json", "offline reconciliation"),
    "gerrit": ("gerrit-replay.json", "offline reconciliation"),
    "scm-manager": ("scm-manager-replay.json", "offline reconciliation"),
    "local": (None, "local Git ref and checked tree operations; no PR reader"),
}


def closed_routes(source):
    block = re.search(r"^allow_pairs! \{\n(.*?)^\}", source, re.M | re.S)
    if not block:
        raise ValueError("missing lookup policy block")
    # Reject a changed grammar instead of silently hiding an unparsed row.
    rows = []
    pattern = r'\s*\("([A-Za-z0-9_.-]+)", "([A-Za-z0-9_.-]+)"\),'
    for line in block[1].splitlines():
        if not line.strip():
            continue
        match = re.fullmatch(pattern, line)
        if not match:
            raise ValueError("malformed lookup policy row")
        rows.append(match.groups())
    if not rows or len(rows) != len(set(rows)):
        raise ValueError("missing or duplicate lookup policy rows")
    return set(rows)


def version_modes(source):
    block = re.search(r"enum Versioning \{(.*?)\n\}", source, re.S)
    if not block:
        raise ValueError("missing native versioning enum")
    modes = re.findall(r"^\s*([A-Z][A-Za-z0-9]*),$", block[1], re.M)
    if len(modes) != len(set(modes)) or set(modes) != VERSION_MODES.keys():
        raise ValueError("review changed native versioning modes")
    return {VERSION_MODES[mode] for mode in modes}


def names(values):
    return ", ".join(sorted(values)) if values else "None recorded"


def render(root=ROOT):
    upstream = (root / "docs" / "upstream.md").read_text(encoding="utf-8")
    fixtures = fixture_ids(root)
    managers = upstream_ids(upstream, "Manager")
    datasources = upstream_ids(upstream, "Datasource")
    versions = upstream_ids(upstream, "Versioning")
    platforms = upstream_ids(upstream, "Platform")
    routes = closed_routes((root / "src/isolation/lookup.rs").read_text(encoding="utf-8"))
    modes = version_modes((root / "src/planner/versioning.rs").read_text(encoding="utf-8"))
    if (set(SEPARATE) != managers - fixtures["Manager"]
            or not set(PUBLIC) <= managers
            or not set(LOCK) <= managers
            or set(PLATFORMS) != platforms
            or not set(VERSION_TESTS) <= (versions & modes)):
        raise ValueError("review changed capability inventory")
    for manager, source in routes:
        if manager not in fixtures["Manager"] or source not in fixtures["Datasource"]:
            raise ValueError("route lacks a reviewed fixture identifier")
    for manager, sources in PUBLIC.items():
        if not all((manager, source) in routes for source in sources):
            raise ValueError("public policy lacks a closed route")
    for test, _ in SEPARATE.values():
        if not (root / "tests" / test).is_file():
            raise ValueError("missing specialized adapter evidence")
    for evidence, _ in list(LOCK.values()):
        if not (root / "docs" / evidence).is_file():
            raise ValueError("missing lock boundary evidence")
    for evidence, _ in VERSION_TESTS.values():
        if not (root / evidence).is_file():
            raise ValueError("missing versioning evidence")
    for fixture, _ in PLATFORMS.values():
        if fixture and not (root / "fixtures" / fixture).is_file():
            raise ValueError("missing platform fixture")

    by_manager, by_source = defaultdict(set), defaultdict(set)
    for manager, source in routes:
        by_manager[manager].add(source)
        by_source[source].add(manager)

    lines = [
        "# Provider capability evidence", "",
        "Generated by `python3 scripts/provider_capabilities.py --write`.",
        "Verify offline with no flags. The [reference inventory](upstream.md) sets the row denominator.",
        "The [engineering register](acceptance.md) keeps full acceptance open.",
        "", "Every pinned identifier has one row. **No row establishes full parity.**",
        "The manifest and release fixtures exercise one supported grammar or response shape.",
        "A closed route describes a scope-check contract, not a live registry connection.",
        "A public planning endpoint also requires explicit operator permits.",
        "A lock entry identifies only the narrow separately documented contract.",
        "A missing entry is unclassified, not permission to publish or a claim of absence.",
        "", "## Manager capabilities", "",
        "| Pinned manager | Manifest/adapter evidence | Closed metadata sources | Explicit public planning | Lock evidence |",
        "| --- | --- | --- | --- | --- |",
    ]
    for manager in sorted(managers):
        if manager in fixtures["Manager"]:
            manifest = "[literal fixture, plan/edit/replan](../tests/provider_matrix.rs)"
        else:
            test, contract = SEPARATE[manager]
            manifest = f"[{contract}](../tests/{test})"
        if manager == "unity3d":
            manifest = "[actual editor paired preview](unity-editor.md); legacy package fixture is not editor parity"
        if manager == "haskell-cabal":
            manifest = "[reviewed Cabal PVP range widening](pvp-cabal-reference.md); legacy exact fixture is not source parity"
        if manager == "conan":
            manifest = "[reviewed literal Conan recipe/identity preview](conan-identity-reference.md); ordinary solver and general ranges held"
        if manager == "julia":
            manifest = "[verified exact General project preview](julia-identity-reference.md); legacy generic fixture is not full identity parity"
        if manager == "gitlabci":
            manifest = "[reviewed literal GitLab component partial-version preview](gitlab-component-source.md); execution, aliases and general CI shape held"
        if manager == "typst":
            manifest = "[reviewed canonical literal Typst preview](typst-coerced-source.md); raw coercion and runtime held"
        if manager == "gomod":
            manifest = "[literal fixture and reviewed finite Go language directive](go-directive-reference.md); toolchain/runtime and automatic language-floor changes held"
        if manager in ("scalafmt", "terraform-version", "terragrunt-version"):
            manifest = "[offline supplied GitHub page stability/age, literal patch and replan](github-release-literals.md); exact numeric pins only"
        if manager == "nodenv":
            manifest = "[original Pi .node-version minor and exact one-file local lifecycle](original-pi-node24-update.md); interpreter and publication held"
        if manager in ("pip_requirements", "pep621", "pipenv"):
            manifest += "; [supplied PyPI project JSON for one exact pin, earliest upload and conditional yanking](pypi-project.md); [paired direct pins, grouped patch and intermediate replan](pypi-project-multiple.md)"
        if manager == "fvm":
            manifest += "; [supplied single exact Flutter stable Linux index, age and same-label channel](fvm-linux.md); SDK/runtime/transport held"
        if manager in ("paket", "cake"):
            manifest += "; [supplied fixed NuGet V3 ordinary unlocked Paket/Cake exact owner](nuget-paket-cake.md); runtime/lock held"
        if manager == "nuget":
            manifest += "; [supplied fixed V3 registration ordinary unlocked project/tool owner](nuget-v3-registration.md); SDK/restore/lock held"
        if manager == "dotnet-sdk":
            manifest += "; [supplied global.json exact SDK stable index and channel observations](dotnet-sdk-index.md); SDK runtime/preview/transport held"
        if manager == "homeassistant-manifest":
            manifest += "; [supplied exact nested custom_components integration requirements](pypi-homeassistant.md); [root plain exact integration manifest and unrelated controls](pypi-homeassistant-root.md); [compact, reordered, CRLF and observed inert metadata layouts](pypi-homeassistant-layout.md); runtime/lock held"
        if manager == "pip_setup":
            manifest += "; [supplied exact root inert literal install_requires single/pair](pypi-pip-setup.md); project code/runtime/lock held"
        if manager == "setup-cfg":
            manifest += "; [supplied exact root install_requires single/pair](pypi-setup-cfg.md); runtime/lock held"
        if manager == "pep723":
            manifest += "; [supplied exact opt-in inert inline metadata single/pair and intermediate edit](pypi-pep723.md); Python code/runtime/lock held"
        if manager == "poetry":
            manifest += "; [supplied exact root Poetry PyPI single/pair pins and intermediate literal edits](pypi-poetry.md); solver, lock and tool held"
        if manager == "deno":
            manifest += "; [supplied exact Deno npm imports, archived metadata and ordinary patch/replan](npm-packument.md); runtime/lock held"
        if manager == "npm":
            manifest += "; [supplied npm exact pins, complete owner coverage and intermediate patches, one through six measured; scoped exact names and encoded source URLs; finite ordinary unlocked caret/tilde ranges; complete optional dependency owners and inert manifest fields; independent ordinary multi-file owner-specific exact selection; root exact npm aliases with separate local and registry selectors](npm-packument.md); [four exact ordinary packageManager intent groups](original-package-manager-lifecycle.md), separate from tool runtime and lock"
        if manager in ("mix", "rebar"):
            manifest += "; [supplied fixed public Hex metadata and exact ordinary equality edits](hex-public.md); tool/lock held"
        if manager == "ansible-galaxy":
            manifest += "; [supplied public V1 single-role metadata, exact stable triples, case-bound created age and offline literal edit/replan](galaxy-role.md); collections and live runtime held"
        if manager == "composer":
            manifest += "; [supplied finite P2 stable exact require/require-dev declarations, archived times and literal patch/replan](packagist-p2.md); PHP/Composer runtime and lock held"
        if manager == "bundler":
            manifest += "; [supplied fixed RubyGems public metadata and ordinary exact Gemfile/gemspec literal edits](rubygems-literal.md); runtime and lock held"
        if manager == "jenkins":
            manifest += "; [supplied ordinary single exact plugin and dated stable metadata](jenkins-plugins.md); runtime/core/transport held"
        if manager == "puppet":
            manifest += "; [supplied fixed Forge page metadata and ordinary Puppetfile stable exact pin edit](puppet-forge.md); tool and lock held"
        if manager == "maven":
            manifest += "; [supplied canonical root direct coordinate and complete finite POM dates, ordinary literal patch/replan](maven-literal.md); solver and lock held"
        if manager == "helmv3":
            manifest += "; [supplied fixed index chart timestamps and single ordinary v2 dependency edit](helm-index.md); runtime and lock held"
        if manager == "html":
            manifest += "; [supplied ordinary single script or preload, exact asset key and stable label edit](html-cdnjs.md); SRI, asset existence and live transport held"
        if manager == "cargo":
            manifest += "; [supplied finite sparse index yanked/date and ordinary exact/bare pin selection](crate-sparse.md); resolver/lock not inferred"
        if manager in ("ruby-version", "asdf", "proto", "mise"):
            manifest += "; [supplied fixed Ruby release index and four distinct root exact runtime owners](ruby-version-index.md); runtime/transport held"
        if manager == "asdf":
            manifest += "; [one three-tool file, supplied Node/Terraform/Terragrunt release selection, grouped edit/replan](asdf-mixed-releases.md); [all single tools and two-tool subsets](asdf-release-subsets.md)"
        if manager == "github-actions":
            manifest += "; [supplied setup-node/go/python builds, stability, age, edit/replan](actions-runtime-pages.md); exact runtime pins, tag separate; [ten exact ordinary pure Action group intents](original-pure-actions-lifecycle.md), separate tag/digest occurrence identity, no execution; [three exact original mixed npm/Action pin group intents](original-mixed-pin-lifecycle.md), synthetic observations separate from local artifact"
        if manager == "nodenv":
            manifest += "; [offline Node LTS/day selection and exact literal patch/replan](node-literal-index.md); [three exact original singleton Node ordinary intent cases](original-singleton-nodenv-lifecycle.md), separate from actual artifact; [two exact mixed application/Node intent groups](original-mixed-app-node-lifecycle.md)"
        if manager == "nvm":
            manifest = "[offline supplied Node index LTS/day selection, prefix normalization and literal patch/replan](node-literal-index.md); exact triples only"
        if manager == "rust-toolchain":
            manifest = "[reviewed finite Rust channel preview](rust-toolchain-release-reference.md); host/runtime execution and automatic publication held"
        lock = "Unclassified"
        if manager == "nodenv":
            lock = "No lock edit in this reviewed case"
        if manager in LOCK:
            evidence, contract = LOCK[manager]
            lock = f"[{contract}]({evidence})"
        if manager == "gomod":
            lock += "; [grouped two selected direct modules sharing a selected indirect minimum and exact checksum history](go-mvs-grouped-candidate.md); [single direct update with independent and shared terminal indirect fanout](go-mvs-fanout-candidate.md); [successive checksum history and selective unchanged indirect owner](go-mvs-fanout-recovery-candidate.md); [direct-only fanout update retaining both indirect owners](go-mvs-fanout-direct-only-candidate.md); [three direct owners and terminal indirect leaves](go-mvs-fanout-three-candidate.md); [one new independently terminal indirect leaf](go-mvs-fanout-add-candidate.md); [following ordinary update of the introduced independent terminal leaf](go-mvs-fanout-add-successive-candidate.md); [removed terminal requirement, default explicit indirect retained](go-mvs-fanout-remove-candidate.md); [subsequent shared indirect update with disconnected explicit terminal retained](go-mvs-fanout-remove-successive-candidate.md)"
        if manager == "cargo":
            lock += "; [two exact direct parents and shared-child grouped local lifecycle](cargo-grouped-candidate.md); [ordinary two-parent shared-child caret overlap](cargo-overlap-candidate.md); [ordinary incompatible major child split with qualified edges](cargo-split-candidate.md)"
        lines.append(f"| {manager} | {manifest} | {names(by_manager[manager])} | "
                     f"{names(PUBLIC.get(manager))} | {lock} |")

    lines += [
        "", "## Datasource capabilities", "",
        "| Pinned datasource | Response evidence | Closed manager scopes | Explicit public planning |",
        "| --- | --- | --- | --- |",
    ]
    for source in sorted(datasources):
        page = "[single-page fixture](../tests/registry_matrix.rs)" if source in fixtures["Datasource"] else "Unclassified"
        if source == "hackage":
            page = "[reviewed exact Hackage response and PVP](pvp-cabal-reference.md); legacy single-page inventory separate"
        if source == "conan":
            page = "[reviewed single default YAML/private channel response](conan-identity-reference.md); legacy names-only inventory separate"
        if source in ("julia", "julia-general-metadata"):
            page = "[paired General metadata review](julia-identity-reference.md); legacy single-page inventory separate"
        if source == "gitlab-tags":
            page = "[reviewed complete finite component tag response](gitlab-component-source.md); actual transport and CI authority held"
        if source == "typst":
            page = "[reviewed complete finite dated index](typst-coerced-source.md); actual transport and installation held"
        if source == "golang-version":
            page = "[reviewed finite dated Go release history](go-directive-reference.md); source transport and target runtime held"
        if source == "github-releases":
            page = "[supplied terminal page: draft, prerelease and UTC age in three literal managers](github-release-literals.md); pagination, transport and pending reporting held; separate [setup-action runtime builds](actions-runtime-pages.md) and [three-tool asdf input](asdf-mixed-releases.md), [all singles and pairs](asdf-release-subsets.md)"
        if source == "npm":
            page += "; [supplied packument latest, deprecation and upload metadata, complete owner coverage and intermediate patches, one through six measured; separate scoped exact-name evidence and finite ordinary caret/tilde source selection; optional owner and inert manifest metadata; independent multi-file owner-specific selection; root exact npm alias identities](npm-packument.md); general/live/lock held"
        if source == "pypi":
            page += "; [supplied project JSON exact pin, earliest upload and conditional yanking](pypi-project.md); [paired direct pins](pypi-project-multiple.md); [exact root Poetry single/pair](pypi-poetry.md); [explicit opt-in inert inline metadata](pypi-pep723.md); [root setup.cfg install_requires](pypi-setup-cfg.md); [root setup.py inert literal install_requires](pypi-pip-setup.md); [nested custom_components integration manifest](pypi-homeassistant.md); [root plain exact integration manifest](pypi-homeassistant-root.md); [ordinary supported layouts and inert metadata](pypi-homeassistant-layout.md); transport and general versions held"
        if source == "hex":
            page += "; [supplied fixed public Hex release metadata and ordinary age selection](hex-public.md); live transport and lock held"
        if source == "galaxy":
            page += "; [supplied finite V1 role page, exact owner case and created age](galaxy-role.md); other page/collection and transport held"
        if source == "flutter-version":
            page += "; [supplied stable Linux release metadata and fractional date boundary](fvm-linux.md); SDK/runtime/transport held"
        if source == "nuget":
            page += "; [supplied fixed NuGet V3 registration, listed/version/date evidence](nuget-v3-registration.md); [Paket and explicit-bump Cake ordinary owners](nuget-paket-cake.md); SDK/restore/transport held"
        if source == "dotnet-version":
            page += "; [supplied fixed release index and four channel SDK pages](dotnet-sdk-index.md); runtime/preview/transport held"
        if source == "jenkins-plugins":
            page += "; [supplied fixed two-response plugin metadata, publication and build date](jenkins-plugins.md); runtime/transport held"
        if source == "puppet-forge":
            page += "; [supplied fixed four-release public page and created_at offset-aware age](puppet-forge.md); transport and broader metadata held"
        if source == "ruby-version":
            page += "; [supplied fixed release-list stable day metadata and four root owner modes](ruby-version-index.md); runtime/transport held"
        if source == "rubygems":
            page += "; [supplied fixed day-only V1 versions and compact single gem metadata](rubygems-literal.md); runtime and lock held"
        if source == "packagist":
            page += "; [supplied finite P2 pages, explicit stable labels and time, ordinary literal patch/replan](packagist-p2.md); platform, transport and other minified metadata held"
        if source == "galaxy-collection":
            page += "; [fixed observed nonterminal V3 page plus three details, source-only](galaxy-collection-page.md); complete catalog admission held"
        if source == "maven":
            page += "; [supplied exact coordinate metadata and POM outcomes with ordinary literal edit](maven-literal.md); review, transport and solver remain separate"
        if source == "helm":
            page += "; [supplied fixed Helm repository index chart releases, timestamps and ordinary age selection](helm-index.md); live transport and digest writes held"
        if source == "cdnjs":
            page += "; [supplied ordinary HTML script/preload asset key and exact stable edit](html-cdnjs.md); SRI, asset existence and live transport held"
        if source == "crate":
            page += "; [supplied ordinary sparse index metadata and age](crate-sparse.md); legacy API and live transport separate"
        if source == "node-version":
            page = "[supplied Node distribution index UTC days and LTS flags, original Pi engine/nodenv](original-node-index.md); finite input, live transport/exact release time/complete history held; separate [offline NVM/nodenv literal updates](node-literal-index.md) and [three-tool asdf input](asdf-mixed-releases.md), [all singles and pairs](asdf-release-subsets.md)"
        if source == "rust-version":
            page = "[reviewed official manifests.txt channel response](rust-toolchain-release-reference.md); actual transport and installation held"
        if source == "aws-eks-addon":
            page = "[reviewed exact scoped addon response projection](eks-addon-scope.md); AWS transport, profile/credentials, cluster and custom manager authority held"
        public = {manager for manager, sources in PUBLIC.items() if source in sources}
        lines.append(f"| {source} | {page} | {names(by_source[source])} | {names(public)} |")

    lines += [
        "", "## Versioning capabilities", "",
        "| Pinned versioning module | Explicit native mode | Narrow evidence |",
        "| --- | --- | --- |",
    ]
    for mode in sorted(versions):
        evidence = "Unclassified separate comparator"
        if mode in VERSION_TESTS:
            test, contract = VERSION_TESTS[mode]
            evidence = f"[{contract}](../{test})"
        elif mode == "pvp":
            evidence = "[Reviewed canonical bounded Cabal widening](pvp-cabal-reference.md); automatic full comparator not classified"
        elif mode == "conan":
            evidence = "[Reviewed stable exact recipe preview](conan-identity-reference.md); general automatic comparator/ranges not classified"
        elif mode == "julia":
            evidence = "[Reviewed exact General package preview](julia-identity-reference.md); ranges and automatic comparator not classified"
        elif mode == "semver-partial":
            evidence = "[Reviewed canonical exact/partial/latest GitLab component preview](gitlab-component-source.md); general automatic comparator/runtime not classified"
        elif mode == "semver-coerced":
            evidence = "[Reviewed canonical exact/partial Typst preview](typst-coerced-source.md); raw coercion and automatic comparator not classified"
        elif mode == "go-mod-directive":
            evidence = "[Reviewed exact Go language floor/source literal preview](go-directive-reference.md); general automatic comparator/runtime not classified"
        elif mode == "rust-release-channel":
            evidence = "[Reviewed finite canonical stable/beta/nightly channel preview](rust-toolchain-release-reference.md); general automatic comparator/runtime not classified"
        elif mode == "aws-eks-addon":
            evidence = "[Reviewed canonical four-coordinate exact addon pin](eks-addon-scope.md); general automatic/custom manager comparator not classified"
        elif mode == "unity3d":
            evidence = "[Reviewed stable editor pair preview](unity-editor.md); automatic full comparator not classified"
        elif mode == "node" and "node-locked-pin" in modes:
            evidence = "Scoped [staged node-locked-pin extension](node-locked-pin.md), not the upstream raw Node pin/replace pipeline; separate [original Pi nodenv minor and unchanged engine range](original-pi-node24-update.md), not a general comparator"
        lines.append(f"| {mode} | {'Present' if mode in modes else 'Not classified as a separate mode'} | {evidence} |")
    lines += ["", f"Additional local modes outside the pinned identifiers: {names(modes - versions)}.",
              "", "## Platform capabilities", "",
              "| Pinned platform | Current narrow operation contract | Evidence |",
              "| --- | --- | --- |"]
    for platform in sorted(platforms):
        fixture, contract = PLATFORMS[platform]
        evidence = f"[offline fixture](../fixtures/{fixture})" if fixture else "[local Git checks](architecture.md#local-git-publication)"
        lines.append(f"| {platform} | {contract} | {evidence} |")
    lines += [
        "", "## Acceptance boundary", "",
        "The next implementation slice must add behavioral coverage with a concrete",
        "reference input and runtime result, not change a cell merely to claim completion.",
        "All required scope, isolation, lifecycle, recovery and production-equivalent",
        "evidence is recorded separately. Revisit this ledger when the fixed reference,",
        "fixture contracts, dispatch policy or native versioning vocabulary changes.",
    ]
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    generated = render()
    if args.write:
        REPORT.write_text(generated, encoding="utf-8")
        return 0
    old = REPORT.read_text(encoding="utf-8") if REPORT.exists() else ""
    if old == generated:
        return 0
    sys.stdout.writelines(difflib.unified_diff(
        old.splitlines(True), generated.splitlines(True), fromfile="checked-in", tofile="current"))
    return 1


if __name__ == "__main__":
    sys.exit(main())
