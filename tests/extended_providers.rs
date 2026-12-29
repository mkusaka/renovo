use renovo::Update;
use renovo::providers::{edit, extract};

fn roundtrip(file: &str, source: &str, expected: &str, key: &str) -> Result<(), String> {
    let deps = extract(file, source)?;
    assert_eq!(deps.len(), 1, "{file}");
    let dep = &deps[0];
    assert_eq!(dep.manager, expected);
    assert_eq!(format!("{}:{}", dep.datasource, dep.name), key);
    let update = Update {
        dep: dep.clone(),
        next: "1.4.5".into(),
    };
    let out = edit(source, &update)?;
    assert_eq!(out, source.replace("1.2.3", "1.4.5"));
    let after = extract(file, &out)?;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].current, dep.current.replace("1.2.3", "1.4.5"));
    assert!(edit(&out, &update).is_err());
    Ok(())
}

#[test]
fn line_managers_preserve_comments_and_layout() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "requirements/dev.txt",
            "# ü\r\nfoo[bar] == 1.2.3 ; os_name == 'posix' # optional\r\n",
            "pip_requirements",
            "pypi:foo",
        ),
        (
            "go.mod",
            "require (\n  example.org/mod v1.2.3 // indirect\n)\n",
            "gomod",
            "go:example.org/mod",
        ),
        (
            "api/go.mod",
            "  require  example.org/mod v1.2.3\n",
            "gomod",
            "go:example.org/mod",
        ),
        (
            "Chart.yaml",
            "name: root\nversion: 0.0.1\ndependencies:\n  - name: foo\n    version: '1.2.3' # note\n    repository: https://example.invalid\n",
            "helmv3",
            "helm:foo",
        ),
        (
            "composer.json",
            r#"{"require":{"php":"8.1.0","example/lib":"^1.2.3"}}"#,
            "composer",
            "packagist:example/lib",
        ),
        (
            "main.tf",
            "terraform {\n  required_providers {\n    aws = {\n      version = \"~> 1.2.3\"\n      source = \"hashicorp/aws\"\n    }\n  }\n}\n",
            "terraform",
            "terraform-provider:hashicorp/aws",
        ),
        (
            "module.tf",
            "module \"vpc\" {\n  source = \"example/vpc/aws\"\n  version = \"1.2.3\" # pin\n}\n",
            "terraform",
            "terraform-module:example/vpc/aws",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    Ok(())
}

#[test]
fn xml_readers_are_structural() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "Directory.Packages.props",
            r#"<Project><ItemGroup><PackageVersion Include="Example" Version="1.2.3" /></ItemGroup></Project>"#,
            "nuget",
            "nuget:Example",
        ),
        (
            "app.csproj",
            r#"<Project><ItemGroup><PackageReference Include="Example"><Version> 1.2.3 </Version></PackageReference></ItemGroup></Project>"#,
            "nuget",
            "nuget:Example",
        ),
        (
            "packages.config",
            r#"<packages><package version='1.2.3' id='Example' /></packages>"#,
            "nuget",
            "nuget:Example",
        ),
        (
            "pom.xml",
            r#"<project xmlns="urn:test"><version>0.1.0</version><dependencies><dependency><groupId>org.example</groupId><artifactId>foo</artifactId><version>1.2.3</version></dependency></dependencies></project>"#,
            "maven",
            "maven:org.example:foo",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    Ok(())
}

#[test]
fn unsupported_references_are_never_rewritten() -> Result<(), String> {
    for (file, content) in [
        (
            "go.mod",
            "exclude bad.example v1.0.0\nreplace host/sub v1.0.0 => local\n",
        ),
        (
            "app.fsproj",
            r#"<Project><!-- <PackageReference Include="A" Version="1.0.0" /> --><ItemGroup><PackageReference Include="A" Version="$(PackageVersion)"/></ItemGroup></Project>"#,
        ),
        (
            "main.tf",
            r#"/* module "example" { source = "foo/bar/baz" version = "1.0.0" } */"#,
        ),
        (
            "requirements.txt",
            "-r more.txt\n# hi==1.0.0\na==1.0.0 --hash=sha256:abcdef\n",
        ),
        (
            "Chart.yaml",
            "dependencies:\n- name: local\n  repository: file://local\n  version: 1.0.0\n",
        ),
    ] {
        assert!(extract(file, content)?.is_empty(), "{file}");
    }
    assert!(extract("pom.xml", "<project>").is_err());
    assert!(extract("go.mod", "require (").is_err());
    Ok(())
}

#[test]
fn toml_catalogs_preserve_other_fields() -> Result<(), String> {
    for (file, content, manager, key) in [
        (
            "pyproject.toml",
            "[project]\ndependencies = ['foo[extra]==1.2.3; python_version > \"3.0\"']\n",
            "pep621",
            "pypi:foo",
        ),
        (
            "pyproject.toml",
            "[tool.poetry.group.dev.dependencies]\nfoo = {version='^1.2.3',optional=true}\n",
            "poetry",
            "pypi:foo",
        ),
        (
            "Pipfile",
            "[dev-packages]\nfoo='==1.2.3'\n",
            "pipenv",
            "pypi:foo",
        ),
        (
            "gradle/libs.versions.toml",
            "[libraries]\nfoo='org.example:widget:1.2.3'\n",
            "gradle",
            "maven:org.example:widget",
        ),
        (
            "libs.versions.toml",
            "[libraries]\nfoo={module='org.example:widget', version='1.2.3'}\n",
            "gradle",
            "maven:org.example:widget",
        ),
    ] {
        roundtrip(file, content, manager, key)?;
    }
    Ok(())
}
