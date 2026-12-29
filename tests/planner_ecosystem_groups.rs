//! Pinned branchifyUpgrades observations from scripts/ecosystem_groups_oracle.py.
use renovo::{Dependency, planner::plan};

#[test]
fn pulumi_retains_per_datasource_slugs_and_drupal_matches_exact_prefix() -> Result<(), String> {
    let cases = [
        ("npm", "npm", "@pulumi/aws", "Pulumi [pulumi-node]"),
        ("npm", "npm", "pulumi-aws", "npm:pulumi-aws"),
        (
            "pip_requirements",
            "pypi",
            "pulumi-aws",
            "Pulumi [pulumi-python]",
        ),
        ("pip_requirements", "pypi", "pulumi", "pypi:pulumi"),
        ("gomod", "go", "github.com/pulumi/aws", "Pulumi [pulumi-go]"),
        ("maven", "maven", "com.pulumi:aws", "Pulumi [pulumi-java]"),
        ("nuget", "nuget", "Pulumi.Aws", "Pulumi [pulumi-dotnet]"),
        ("composer", "packagist", "drupal/core", "Drupal core"),
        (
            "composer",
            "packagist",
            "drupal/core-recommended",
            "Drupal core",
        ),
        (
            "composer",
            "packagist",
            "drupal/corex",
            "packagist:drupal/corex",
        ),
    ];
    let deps: Vec<_> = cases
        .iter()
        .map(|&(manager, datasource, name, _)| Dependency {
            manager: manager.into(),
            datasource: datasource.into(),
            name: name.into(),
            file: "manifest".into(),
            current: "1.0.0".into(),
        })
        .collect();
    let releases = deps
        .iter()
        .map(|d| (format!("{}:{}", d.datasource, d.name), vec!["1.1.0".into()]))
        .collect();
    let groups = plan(
        "{extends:['group:pulumi','group:drupal-core','group:allDigest']}",
        &deps,
        &releases,
    )?;
    assert_eq!(groups.len(), 9);
    for (dep, (_, _, _, label)) in deps.iter().zip(cases) {
        assert!(
            groups
                .iter()
                .any(|g| g.name == label && g.updates.iter().any(|u| u.dep == *dep))
        );
    }
    Ok(())
}
