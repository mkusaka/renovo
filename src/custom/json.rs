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

pub(super) fn parse(content: &str) -> Result<Node<'_>, String> {
    if content.len() > 1024 * 1024 {
        return Err("custom JSON exceeds limit".into());
    }
    serde_json::from_str(content).map_err(|_| "invalid or ambiguous custom JSON".into())
}

struct Path(Vec<String>);

impl Path {
    fn new(text: &str) -> Result<Self, String> {
        let mut keys = Vec::new();
        for part in text.split('.') {
            if keys.len() >= 16
                || part.is_empty()
                || part.len() > 128
                || part.as_bytes()[0].is_ascii_digit()
                || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err("unsupported JSON path".into());
            }
            keys.push(part.to_owned());
        }
        Ok(Self(keys))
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

pub(super) struct Projection {
    selector: Path,
    name: Field,
    datasource: Field,
    current: Path,
}

impl Projection {
    pub(super) fn compile(raw: &str, spec: &Spec) -> Result<Self, String> {
        let (prefix, body) = raw
            .trim()
            .split_once('{')
            .ok_or("missing JSON object projection")?;
        let selector = match prefix.trim() {
            "" | "$." => Path(vec![]),
            expr => {
                let path = expr.strip_suffix('.').ok_or("invalid JSON selector")?;
                Path::new(path.strip_prefix("$.").unwrap_or(path))?
            }
        };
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
        Ok(Self {
            selector,
            name: name.ok_or("missing JSON name")?,
            datasource: datasource.ok_or("missing JSON datasource")?,
            current: current.ok_or("missing JSON current value")?,
        })
    }

    pub(super) fn collect(
        &self,
        root: &Node<'_>,
        content: &str,
        file: &str,
        hits: &mut Vec<Hit>,
    ) -> Result<(), String> {
        self.visit(root, &self.selector.0, content, file, hits)
    }

    // JSONata maps a path step over each input row in order. Keep the
    // original borrowed nodes so inner arrays need no flattened copy.
    fn visit(
        &self,
        value: &Node<'_>,
        keys: &[String],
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
                    self.visit(next, rest, content, file, hits)?;
                }
                continue;
            }
            let Some(Node::Text(Cow::Borrowed(version))) = self.current.get(row) else {
                return Err("expected literal JSON version".into());
            };
            // Borrowed JSON strings are subslices of content. Validate the
            // offset and its bytes before retaining a range for publication.
            let start = (version.as_ptr() as usize)
                .checked_sub(content.as_ptr() as usize)
                .ok_or("invalid JSON range")?;
            let end = start
                .checked_add(version.len())
                .ok_or("invalid JSON range")?;
            if content.get(start..end) != Some(*version) {
                return Err("invalid JSON source span".into());
            }
            if hits.len() >= 4096 {
                return Err("too many custom matches".into());
            }
            hits.push(Hit::new(
                JSON_MANAGER,
                file,
                self.name.resolve(row)?,
                self.datasource.resolve(row)?,
                version,
                start..end,
            )?);
        }
        Ok(())
    }
}
