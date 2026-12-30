//! Match literal, fully qualified runtime pins. Do not resolve channels or aliases.
use super::{Hit, hit};
use toml_edit::ImDocument;

fn tool(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "node" | "nodejs" => Some(("node-version", "node")),
        "python" => Some(("python-version", "python")),
        "ruby" => Some(("ruby-version", "ruby")),
        "bun" => Some(("npm", "bun")),
        "terraform" => Some(("github-releases", "hashicorp/terraform")),
        "terragrunt" => Some(("github-releases", "gruntwork-io/terragrunt")),
        "opentofu" => Some(("github-releases", "opentofu/opentofu")),
        "bazel" => Some(("github-releases", "bazelbuild/bazel")),
        "rust" => Some(("rust", "rust")),
        "golang" | "go" => Some(("golang-version", "go")),
        _ => None,
    }
}

pub(super) fn parse(file: &str, content: &str, name: &str) -> Result<Vec<Hit>, String> {
    let mut hits = Vec::new();
    let (manager, runtime) = match name {
        ".bun-version" => ("bun-version", "bun"),
        ".terraform-version" => ("terraform-version", "terraform"),
        ".terragrunt-version" => ("terragrunt-version", "terragrunt"),
        ".opentofu-version" => ("opentofu-version", "opentofu"),
        ".bazelversion" => ("bazelversion", "bazel"),
        ".nvmrc" => ("nvm", "node"),
        ".node-version" => ("nodenv", "node"),
        ".ruby-version" => ("ruby-version", "ruby"),
        ".python-version" => ("pyenv", "python"),
        ".go-version" => ("go-version", "go"),
        "rust-toolchain.toml" | "rust-toolchain"
            if content.trim_start().starts_with('[') || name.ends_with(".toml") =>
        {
            let doc = ImDocument::parse(content).map_err(|_| "invalid toolchain TOML")?;
            if let Some(item) = doc
                .as_table()
                .get("toolchain")
                .and_then(|t| t.get("channel"))
                && let (Some(value), Some(span)) = (item.as_str(), item.span())
                && super::runtime_pin(value)
                && span.len() == value.len() + 2
                && content.get(span.start + 1..span.end - 1) == Some(value)
            {
                hits.push(hit(
                    file,
                    content,
                    ("rust-toolchain", "rust"),
                    "rust",
                    span.start + 1..span.end - 1,
                ));
            }
            return Ok(hits);
        }
        "rust-toolchain" => ("rust-toolchain", "rust"),
        ".tool-versions" => ("asdf", ""),
        _ => return Ok(hits),
    };
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let raw = line
            .split_once('#')
            .map_or(line, |(code, _)| code)
            .trim_end();
        let end = offset + raw.len();
        offset += line.len();
        let mut parts = raw.split_whitespace();
        let key = if manager == "asdf" {
            parts.next().unwrap_or_default()
        } else {
            runtime
        };
        let Some((source, package)) = tool(key) else {
            continue;
        };
        let Some(version) = parts.next() else {
            continue;
        };
        if parts.next().is_some() || !super::runtime_pin(version) {
            continue;
        }
        hits.push(hit(
            file,
            content,
            (manager, source),
            package,
            end - version.len()..end,
        ));
    }
    Ok(hits)
}

// The upstream manager reads an array's first selector as primary. Do
// not infer which entry to edit when a tool has multiple selectors.
fn single_node_pin(value: &toml_edit::Value) -> Option<&toml_edit::Value> {
    let selector = match value.as_array() {
        Some(array) if array.len() == 1 => array.get(0)?,
        Some(_) => return None,
        None => value,
    };
    let version = match selector.as_inline_table() {
        Some(table) if table.len() == 1 => table.get("version")?,
        Some(_) => return None,
        None => selector,
    };
    super::numeric_pin(version.as_str()?)
        .is_some_and(|(_, precision)| precision == 3)
        .then_some(version)
}

pub(super) fn tools(file: &str, content: &str, manager: &str) -> Result<Vec<Hit>, String> {
    let doc = ImDocument::parse(content).map_err(|_| "invalid tool versions TOML")?;
    let mut hits = Vec::new();
    let tools: Option<&dyn toml_edit::TableLike> = if manager == "proto" {
        Some(doc.as_table())
    } else {
        doc.as_table()
            .get("tools")
            .and_then(toml_edit::Item::as_table_like)
    };
    if let Some(tools) = tools {
        if manager == "mise" && tools.get("node").is_some() && tools.get("nodejs").is_some() {
            return Err("ambiguous mise node selectors".into());
        }
        for (key, pin) in tools.iter() {
            let Some(pin) = pin.as_value() else {
                continue;
            };
            let pin = if pin.is_str() {
                pin
            } else if manager == "mise"
                && key == "node"
                && tools.len() == 1
                && doc.as_table().len() == 1
            {
                let Some(selected) = single_node_pin(pin) else {
                    continue;
                };
                selected
            } else {
                continue;
            };
            if let Some((source, name)) = tool(key)
                && let (Some(value), Some(span)) = (pin.as_str(), pin.span())
                && super::runtime_pin(value)
                && span.len() == value.len() + 2
                && content.get(span.start + 1..span.end - 1) == Some(value)
            {
                hits.push(hit(
                    file,
                    content,
                    (manager, source),
                    name,
                    span.start + 1..span.end - 1,
                ));
            }
        }
    }
    Ok(hits)
}

pub(super) fn bazelisk(file: &str, content: &str) -> Vec<Hit> {
    let mut version = None;
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let text = line.trim();
        let end = offset + line.trim_end().len();
        offset += line.len();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let Some((key, value)) = text.split_once('=') else {
            return Vec::new();
        };
        if matches!(
            key.trim(),
            "BAZELISK_BASE_URL" | "BAZELISK_FORMAT_URL" | "BAZELISK_VERIFY_SHA256"
        ) {
            return Vec::new();
        }
        if key.trim() == "USE_BAZEL_VERSION" {
            let pin = value.trim();
            if version.is_some() || !super::runtime_pin(pin) {
                return Vec::new();
            }
            version = Some(hit(
                file,
                content,
                ("bazelisk", "github-releases"),
                "bazelbuild/bazel",
                end - pin.len()..end,
            ));
        }
    }
    version.into_iter().collect()
}

pub(super) fn runtime_txt(file: &str, content: &str) -> Vec<Hit> {
    let Some(pin) = content.trim().strip_prefix("python-") else {
        return Vec::new();
    };
    if !super::runtime_pin(pin) {
        return Vec::new();
    }
    let end = content.trim_end().len();
    vec![hit(
        file,
        content,
        ("runtime-version", "python-version"),
        "python",
        end - pin.len()..end,
    )]
}
