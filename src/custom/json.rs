//! A structural subset of JSONata object projections. No expression evaluator.
use super::{Hit, JSON_MANAGER, Spec};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use std::{borrow::Cow, collections::BTreeMap, fmt};

// A borrowed string identifies the exact source bytes which may be replaced.
// Escaped strings can supply metadata but are never writable version spans.
pub(super) enum Node<'a> {
    Object(BTreeMap<String, Node<'a>>),
    Array(Vec<Node<'a>>),
    Text(Cow<'a, str>),
    Other,
}

struct Reader;
impl<'de> Visitor<'de> for Reader {
    type Value = Node<'de>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let mut fields = BTreeMap::new();
        while let Some(key) = map.next_key::<String>()? {
            if fields.insert(key, map.next_value()?).is_some() {
                return Err(M::Error::custom("duplicate JSON field"));
            }
        }
        Ok(Node::Object(fields))
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
        let mut entries = Vec::new();
        while let Some(entry) = seq.next_element()? {
            entries.push(entry);
        }
        Ok(Node::Array(entries))
    }
    fn visit_borrowed_str<E: Error>(self, v: &'de str) -> Result<Self::Value, E> {
        Ok(Node::Text(Cow::Borrowed(v)))
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<Self::Value, E> {
        Ok(Node::Text(Cow::Owned(v.into())))
    }
    fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(Node::Other)
    }
    fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
        Ok(Node::Other)
    }
    fn visit_i64<E: Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(Node::Other)
    }
    fn visit_u64<E: Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(Node::Other)
    }
    fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(Node::Other)
    }
}
impl<'de> Deserialize<'de> for Node<'de> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(Reader)
    }
}

// Mask comments and trailing commas with spaces. Never change byte offsets
// or allocate a second document for ordinary JSON. Serde still validates
// string escapes, object keys, numbers and every structural delimiter.
pub(super) fn mask(text: &str) -> Result<Cow<'_, str>, String> {
    let bytes = text.as_bytes();
    let mut out = Cow::Borrowed(bytes);
    let mut comma = None;
    let mut quoted = false;
    let mut previous = None;
    let mut i = 0;
    while i < bytes.len() {
        let ch = bytes[i];
        if quoted {
            match ch {
                b'\\' => i += 1,
                b'"' => quoted = false,
                _ => {}
            }
        } else if ch == b'/' && matches!(bytes.get(i + 1), Some(b'/' | b'*')) {
            let start = i;
            i += 2;
            if bytes[start + 1] == b'/' {
                while i < bytes.len() && !matches!(bytes[i], b'\r' | b'\n') {
                    i += 1;
                }
            } else {
                let end = text[i..].find("*/").ok_or("unterminated JSON comment")?;
                i += end + 2;
            }
            out.to_mut()[start..i].fill(b' ');
            continue;
        } else if !matches!(ch, b' ' | b'\t' | b'\r' | b'\n') {
            if matches!(ch, b'}' | b']')
                && let Some(pos) = comma
            {
                out.to_mut()[pos] = b' ';
            }
            comma =
                (ch == b',' && !matches!(previous, None | Some(b'{' | b'[' | b','))).then_some(i);
            previous = Some(ch);
            quoted = ch == b'"';
        }
        i += 1;
    }
    match out {
        Cow::Borrowed(_) => Ok(Cow::Borrowed(text)),
        Cow::Owned(data) => String::from_utf8(data)
            .map(Cow::Owned)
            .map_err(|_| "invalid JSON text".into()),
    }
}

pub(super) fn parse(content: &str) -> Result<Node<'_>, String> {
    if content.len() > 1024 * 1024 {
        return Err("custom JSON exceeds limit".into());
    }
    serde_json::from_str(content).map_err(|_| "invalid or ambiguous custom JSON".into())
}

struct Path(Vec<String>);

impl Path {
    fn new(mut text: &str) -> Result<Self, String> {
        let mut keys = Vec::new();
        loop {
            // Quoted names are literal object keys. A dot within the quotes
            // never causes descent, and escapes and expressions are rejected.
            let (part, remaining) = if let Some(quoted) = text.strip_prefix('`') {
                let (key, tail) = quoted.split_once('`').ok_or("unterminated JSON key")?;
                if !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" _-./@".contains(&b))
                {
                    return Err("unsupported quoted JSON key".into());
                }
                (key, tail)
            } else {
                let (key, tail) = text.split_at(text.find('.').unwrap_or(text.len()));
                if key.starts_with(|c: char| c.is_ascii_digit())
                    || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || matches!(key, "true" | "false" | "null" | "and" | "or" | "in")
                {
                    return Err("unsupported JSON identifier".into());
                }
                (key, tail)
            };
            if keys.len() >= 16 || part.is_empty() || part.len() > 128 {
                return Err("unsupported JSON path".into());
            }
            keys.push(part.to_owned());
            if remaining.is_empty() {
                return Ok(Self(keys));
            }
            text = remaining.strip_prefix('.').ok_or("invalid JSON path")?;
        }
    }

    fn get<'a, 'b>(&self, mut value: &'a Node<'b>) -> Option<&'a Node<'b>> {
        for key in &self.0 {
            let Node::Object(fields) = value else {
                return None;
            };
            value = fields.get(key)?;
        }
        Some(value)
    }
}

enum Field {
    Literal(String),
    Path(Path),
}
impl Field {
    fn compile(raw: &str) -> Result<Self, String> {
        if raw.starts_with('"') {
            return serde_json::from_str(raw)
                .map(Self::Literal)
                .map_err(|_| "invalid JSON literal".into());
        }
        Ok(Self::Path(Path::new(raw)?))
    }
    fn resolve(&self, row: &Node<'_>) -> Result<String, String> {
        match self {
            Self::Literal(value) => Ok(value.clone()),
            Self::Path(path) => match path.get(row) {
                Some(Node::Text(value)) => Ok(value.to_string()),
                _ => Err("expected a JSON string field".into()),
            },
        }
    }
}

// Filter only the last path step, before resolving any projected fields.
// Keep unfiltered traversal allocation-free after configuration parsing.
struct Selector {
    path: Path,
    filter: Option<Box<Filter>>,
    index: Option<usize>,
}

struct Filter {
    key: String,
    expected: String,
    unequal: bool,
}

impl Filter {
    fn compile(raw: &str) -> Result<Self, String> {
        let (field, value) = raw.split_once('=').ok_or("expected JSON string filter")?;
        let unequal = field.ends_with('!');
        let field = field.strip_suffix('!').unwrap_or(field);
        let mut field = Path::new(field.trim())?.0;
        if field.len() != 1 {
            return Err("expected one JSON filter key".into());
        }
        let value = value.trim();
        let quote = value.chars().next().ok_or("missing JSON filter literal")?;
        if !matches!(quote, '\'' | '"') {
            return Err("expected quoted JSON filter literal".into());
        }
        let literal = value
            .strip_prefix(quote)
            .and_then(|s| s.strip_suffix(quote))
            .ok_or("unterminated JSON filter literal")?;
        if !(1..=128).contains(&literal.len())
            || !literal
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" _-./@".contains(&b))
        {
            return Err("unsupported JSON filter literal".into());
        }
        Ok(Self {
            key: field.remove(0),
            expected: literal.to_owned(),
            unequal,
        })
    }

    fn accepts(&self, row: &Node<'_>) -> Result<bool, String> {
        let Node::Object(fields) = row else {
            return Err("expected a JSON filter object".into());
        };
        match fields.get(&self.key) {
            None => Ok(false),
            Some(Node::Text(actual)) => {
                Ok((actual.as_ref() == self.expected.as_str()) != self.unequal)
            }
            _ => Err("expected a JSON filter string".into()),
        }
    }
}

impl Selector {
    fn compile(raw: &str) -> Result<Self, String> {
        if raw == "$" {
            return Ok(Self {
                path: Path(Vec::new()),
                filter: None,
                index: None,
            });
        }
        let (path, filter, index) = if let Some((path, tail)) = raw.split_once('[') {
            let condition = tail.strip_suffix(']').ok_or("invalid JSON filter")?;
            if !condition.is_empty() && condition.bytes().all(|b| b.is_ascii_digit()) {
                if condition.len() > 4 || (condition.len() > 1 && condition.starts_with('0')) {
                    return Err("unsupported JSON index".into());
                }
                let index = condition
                    .parse::<usize>()
                    .map_err(|_| "invalid JSON index")?;
                if index > 4095 {
                    return Err("unsupported JSON index".into());
                }
                (path, None, Some(index))
            } else {
                (path, Some(Box::new(Filter::compile(condition)?)), None)
            }
        } else {
            (raw, None, None)
        };
        Ok(Self {
            path: if path == "$" && index.is_some() {
                Path(Vec::new())
            } else {
                Path::new(path.strip_prefix("$.").unwrap_or(path))?
            },
            filter,
            index,
        })
    }

    fn check_target(&self, current: &Path) -> Result<(), String> {
        if let Some(filter) = &self.filter
            && current.0.first() == Some(&filter.key)
        {
            return Err("JSON filter cannot depend on the edited field".into());
        }
        Ok(())
    }
}

pub(super) struct Projection {
    docker: bool,
    selector: Selector,
    metadata: Metadata,
    current: Path,
}

enum Metadata {
    Projected {
        name: Field,
        datasource: Field,
    },
    Record {
        name: Option<String>,
        datasource: Option<String>,
    },
}

impl Metadata {
    fn resolve(&self, row: &Node<'_>) -> Result<(String, String), String> {
        let (mut name, mut datasource) = match self {
            Self::Record { name, datasource } => (name.as_deref(), datasource.as_deref()),
            Self::Projected { name, datasource } => {
                return Ok((name.resolve(row)?, datasource.resolve(row)?));
            }
        };
        let Node::Object(fields) = row else {
            return Err("expected a dependency record".into());
        };
        // Direct selectors return the whole record. Do not silently discard
        // registry, digest, versioning or other unsupported instructions.
        for (key, value) in fields {
            let Node::Text(text) = value else {
                return Err("expected a dependency string".into());
            };
            match key.as_str() {
                "depName" | "packageName" if name.is_none() => name = Some(text),
                "datasource" if datasource.is_none() => datasource = Some(text),
                "currentValue" => {}
                _ => return Err("unsupported or ambiguous dependency record".into()),
            }
        }
        Ok((
            name.ok_or("missing JSON name")?.to_owned(),
            datasource.ok_or("missing JSON datasource")?.to_owned(),
        ))
    }
}

impl Projection {
    pub(super) fn compile(raw: &str, spec: &Spec) -> Result<Self, String> {
        let raw = raw.trim();
        let Some((prefix, body)) = raw.split_once('{') else {
            return Self::record(raw, spec);
        };
        let path = match prefix.trim() {
            "" => "$",
            expr => expr.strip_suffix('.').ok_or("invalid JSON selector")?,
        };
        let selector = Selector::compile(path)?;
        let mut name = None;
        let mut datasource = None;
        let mut current = None;
        for member in body
            .strip_suffix('}')
            .ok_or("invalid JSON projection")?
            .split(',')
        {
            let (key, value) = member.split_once(':').ok_or("invalid projection field")?;
            let value = value.trim();
            match key.trim() {
                "\"depName\"" | "\"packageName\"" if name.is_none() => {
                    name = Some(Field::compile(value)?)
                }
                "\"datasource\"" if datasource.is_none() => {
                    datasource = Some(Field::compile(value)?)
                }
                "\"currentValue\"" if current.is_none() => current = Some(Path::new(value)?),
                _ => return Err("unsupported or duplicate projection field".into()),
            }
        }
        for template in [&spec.dep_name_template, &spec.package_name_template]
            .into_iter()
            .flatten()
        {
            if name.is_some() || template.contains(['{', '}']) {
                return Err("ambiguous JSON name".into());
            }
            name = Some(Field::Literal(template.clone()));
        }
        if let Some(template) = &spec.datasource_template {
            if datasource.is_some() || template.contains(['{', '}']) {
                return Err("ambiguous JSON datasource".into());
            }
            datasource = Some(Field::Literal(template.clone()));
        }
        let current = current.ok_or("missing JSON current value")?;
        selector.check_target(&current)?;
        Ok(Self {
            docker: spec.docker(),
            selector,
            metadata: Metadata::Projected {
                name: name.ok_or("missing JSON name")?,
                datasource: datasource.ok_or("missing JSON datasource")?,
            },
            current,
        })
    }

    fn record(raw: &str, spec: &Spec) -> Result<Self, String> {
        let selector = Selector::compile(raw)?;
        let current = Path::new("currentValue")?;
        selector.check_target(&current)?;
        let name = spec
            .dep_name_template
            .as_ref()
            .or(spec.package_name_template.as_ref());
        let datasource = spec.datasource_template.as_ref();
        if (spec.dep_name_template.is_some() && spec.package_name_template.is_some())
            || [name, datasource]
                .into_iter()
                .flatten()
                .any(|v| v.is_empty() || v.contains(['{', '}']))
        {
            return Err("ambiguous JSON template".into());
        }
        Ok(Self {
            docker: spec.docker(),
            selector,
            metadata: Metadata::Record {
                name: name.cloned(),
                datasource: datasource.cloned(),
            },
            current,
        })
    }

    pub(super) fn collect(
        &self,
        root: &Node<'_>,
        parsed: &str,
        content: &str,
        file: &str,
        hits: &mut Vec<Hit>,
    ) -> Result<(), String> {
        if let Some(index) = self.selector.index {
            // Unlike unindexed JSONata paths, this finite subset cannot map
            // a positional selector over intermediate arrays or scalars.
            let mut value = root;
            for key in &self.selector.path.0 {
                let Node::Object(fields) = value else {
                    return Err("expected object in indexed JSON path".into());
                };
                let Some(next) = fields.get(key) else {
                    return Ok(());
                };
                value = next;
            }
            let Node::Array(rows) = value else {
                return Err("expected terminal JSON array".into());
            };
            let Some(row) = rows.get(index) else {
                return Ok(());
            };
            if !matches!(row, Node::Object(_)) {
                return Err("expected indexed JSON object".into());
            }
            return self.visit(row, &[], parsed, content, file, hits);
        }
        self.visit(root, &self.selector.path.0, parsed, content, file, hits)
    }

    // JSONata maps a path step over each input row in order. Keep the
    // original borrowed nodes so inner arrays need no flattened copy.
    fn visit(
        &self,
        value: &Node<'_>,
        keys: &[String],
        parsed: &str,
        content: &str,
        file: &str,
        hits: &mut Vec<Hit>,
    ) -> Result<(), String> {
        let rows = match value {
            Node::Array(rows) => rows.as_slice(),
            Node::Object(_) => std::slice::from_ref(value),
            _ => return Err("expected JSON object or array".into()),
        };
        for row in rows {
            if let Some((key, rest)) = keys.split_first() {
                let Node::Object(fields) = row else {
                    return Err("expected JSON path object".into());
                };
                if let Some(next) = fields.get(key) {
                    self.visit(next, rest, parsed, content, file, hits)?;
                }
                continue;
            }
            if let Some(filter) = &self.selector.filter
                && !filter.accepts(row)?
            {
                continue;
            }
            let Some(Node::Text(Cow::Borrowed(version))) = self.current.get(row) else {
                return Err("expected literal JSON version".into());
            };
            // Borrowed JSON strings are subslices of parsed (possibly
            // comment-masked) content. Validate both parsed and original bytes.
            let start = (version.as_ptr() as usize)
                .checked_sub(parsed.as_ptr() as usize)
                .ok_or("invalid JSON range")?;
            let end = start
                .checked_add(version.len())
                .ok_or("invalid JSON range")?;
            if parsed.get(start..end) != Some(*version) || content.get(start..end) != Some(*version)
            {
                return Err("invalid JSON source span".into());
            }
            if hits.len() >= 4096 {
                return Err("too many custom matches".into());
            }
            let (name, datasource) = self.metadata.resolve(row)?;
            hits.push(Hit::new(
                JSON_MANAGER,
                file,
                name,
                datasource,
                version,
                start..end,
                self.docker,
            )?);
        }
        Ok(())
    }
}
