//! Compile update flag tests once. A mask on each part selects its render paths.
use crate::Dependency;

const MAJOR: u8 = 1;
const MINOR: u8 = 2;
const PATCH: u8 = 4;
const DIGEST: u8 = 8;
const PIN_DIGEST: u8 = 16;
const OTHER: u8 = 32;
const ALL: u8 = MAJOR | MINOR | PATCH | DIGEST | PIN_DIGEST | OTHER;

pub(super) fn bit(kind: &str) -> u8 {
    match kind {
        "major" => MAJOR,
        "minor" => MINOR,
        "patch" => PATCH,
        "digest" => DIGEST,
        "pinDigest" => PIN_DIGEST,
        _ => OTHER,
    }
}

pub(super) fn flag(name: &str) -> Option<u8> {
    match name {
        "isMajor" => Some(MAJOR),
        "isMinor" => Some(MINOR),
        "isPatch" => Some(PATCH),
        "isPinDigest" => Some(PIN_DIGEST),
        _ => None,
    }
}

// Only predicates on the finite update type domain can be folded here.
// There is no object lookup, JavaScript evaluation or dynamic helper name.
fn predicate(expression: &str) -> Option<u8> {
    if let Some(test) = flag(expression) {
        return Some(test);
    }
    let body = expression.strip_prefix('(')?.strip_suffix(')')?;
    let mut words = body.split_ascii_whitespace();
    match words.next()? {
        op @ ("and" | "or") => {
            let mut mask = flag(words.next()?)?;
            let mut count = 1;
            for field in words {
                let next = flag(field)?;
                if op == "and" {
                    mask &= next;
                } else {
                    mask |= next;
                }
                count += 1;
            }
            (2..=4).contains(&count).then_some(mask)
        }
        "equals" => {
            let (left, right) = (words.next()?, words.next()?);
            if words.next().is_some() {
                return None;
            }
            let literal = match (left, right) {
                ("updateType", literal) | (literal, "updateType") => literal,
                _ => return None,
            };
            let quote = literal.chars().next()?;
            if !matches!(quote, '\'' | '"') {
                return None;
            }
            let mask = bit(literal.strip_prefix(quote)?.strip_suffix(quote)?);
            (mask != OTHER).then_some(mask)
        }
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Test {
    Update(u8),
    Text(u8),
}

#[derive(Clone, Copy)]
pub(super) struct Mask {
    kinds: u8,
    yes: u8,
    no: u8,
}

impl Mask {
    fn restrict(mut self, test: Test, expected: bool) -> Self {
        match test {
            Test::Update(set) => self.kinds &= if expected { set } else { !set },
            Test::Text(bit) if expected => self.yes |= bit,
            Test::Text(bit) => self.no |= bit,
        }
        self
    }

    pub(super) fn accepts(self, kind: u8, facts: u8) -> bool {
        self.kinds & kind != 0 && facts & self.yes == self.yes && facts & self.no == 0
    }
}

#[derive(PartialEq, Eq)]
enum Field {
    Manager,
    Datasource,
    Dependency,
    Section,
    Package,
    File,
    Directory,
    Parent,
    Current,
}

#[derive(PartialEq, Eq)]
enum TextTest {
    Present,
    Equals(Box<str>),
    Contains(Box<str>),
    Segment {
        index: Option<u8>,
        separator: Box<str>,
        expected: Box<str>,
    },
}

#[derive(PartialEq, Eq)]
pub(super) struct Comparison {
    field: Field,
    test: TextTest,
}

pub(super) fn manager(dep: &Dependency) -> &str {
    // Custom selectors use qualified names, branch templates do not.
    match dep.manager.as_str() {
        crate::custom::MANAGER => "regex",
        crate::custom::JSON_MANAGER => "jsonata",
        name => name,
    }
}

impl Comparison {
    fn parse(expression: &str) -> Option<Self> {
        // Both directory fields use the empty string at repository root.
        if matches!(expression, "parentDir" | "packageFileDir") {
            let field = if expression == "parentDir" {
                Field::Parent
            } else {
                Field::Directory
            };
            return Some(Self {
                field,
                test: TextTest::Present,
            });
        }
        let body = expression.strip_prefix('(')?.strip_suffix(')')?;
        let mut words = body.split_ascii_whitespace();
        let helper = words.next()?;
        let (field, literal, segment) = match helper {
            "includes" => {
                let (field, separator, expected) =
                    super::Lookup::split_args(body.trim_ascii_start().strip_prefix("includes")?)?;
                (field, expected, Some((separator, None)))
            }
            "equals" if words.clone().next() == Some("(lookup") => {
                let args = body
                    .trim_ascii_start()
                    .strip_prefix("equals")?
                    .trim_ascii_start()
                    .strip_prefix("(lookup")?;
                let (lookup, expected) = args.rsplit_once(')')?;
                if !expected.starts_with(|c: char| c.is_ascii_whitespace()) {
                    return None;
                }
                let (field, separator, index) = super::Lookup::indexed(lookup)?;
                (field, expected.trim_ascii(), Some((separator, Some(index))))
            }
            "containsString" | "equals" => {
                let (mut field, mut literal) = (words.next()?, words.next()?);
                if words.next().is_some() {
                    return None;
                }
                if helper == "equals" && field.starts_with(['\'', '"']) {
                    (field, literal) = (literal, field);
                }
                (field, literal, None)
            }
            _ => return None,
        };
        let field = match field {
            "manager" => Field::Manager,
            "datasource" => Field::Datasource,
            "depName" => Field::Dependency,
            "depType" => Field::Section,
            "packageName" => Field::Package,
            "packageFile" => Field::File,
            "packageFileDir" => Field::Directory,
            "parentDir" => Field::Parent,
            "currentValue" => Field::Current,
            _ => return None,
        };
        let quote = literal.chars().next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let literal = literal.strip_prefix(quote)?.strip_suffix(quote)?;
        if literal.len() > 128
            || !literal
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_@/:.".contains(&b))
        {
            return None;
        }
        Some(Self {
            field,
            test: match segment {
                Some((separator, index)) => TextTest::Segment {
                    index,
                    separator: separator.into(),
                    expected: literal.into(),
                },
                None if helper == "equals" => TextTest::Equals(literal.into()),
                None => TextTest::Contains(literal.into()),
            },
        })
    }

    pub(super) fn needs_name(&self) -> bool {
        self.field == Field::Dependency
    }

    pub(super) fn needs_type(&self) -> bool {
        self.field == Field::Section
    }

    pub(super) fn matches(
        &self,
        dep: &Dependency,
        name: &str,
        directory: &str,
        dep_type: Option<&str>,
    ) -> Result<bool, String> {
        let value = match self.field {
            Field::Manager => manager(dep),
            Field::Datasource => dep.datasource.as_str(),
            Field::Dependency => name,
            Field::Section => dep_type.ok_or("group template requires dependency type")?,
            Field::Package => &dep.name,
            Field::File => &dep.file,
            Field::Directory => directory,
            Field::Parent => directory.rsplit('/').next().unwrap_or_default(),
            Field::Current => &dep.current,
        };
        Ok(match &self.test {
            TextTest::Present => !value.is_empty(),
            TextTest::Contains(literal) => value.contains(literal.as_ref()),
            TextTest::Equals(literal) => value == literal.as_ref(),
            TextTest::Segment {
                index,
                separator,
                expected,
            } => {
                let mut parts = value.split(separator.as_ref());
                match index {
                    Some(i) => parts.nth(usize::from(*i)) == Some(expected.as_ref()),
                    None => parts.any(|part| part == expected.as_ref()),
                }
            }
        })
    }
}

struct Block {
    parent: Mask,
    test: Test,
    unless: bool,
    has_else: bool,
}

pub(super) struct Conditions {
    stack: Vec<Block>,
    pub(super) mask: Mask,
    pub(super) comparisons: Vec<Comparison>,
}

impl Conditions {
    pub(super) fn new() -> Self {
        Self {
            stack: Vec::new(),
            mask: Mask {
                kinds: ALL,
                yes: 0,
                no: 0,
            },
            comparisons: Vec::new(),
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.stack.is_empty()
    }

    fn test(&mut self, args: &str) -> Option<Test> {
        if let Some(mask) = predicate(args) {
            return Some(Test::Update(mask));
        }
        let comparison = Comparison::parse(args)?;
        let index = self.comparisons.iter().position(|old| old == &comparison);
        let bit = if let Some(index) = index {
            index
        } else {
            if self.comparisons.len() == 4 {
                return None;
            }
            self.comparisons.push(comparison);
            self.comparisons.len() - 1
        };
        Some(Test::Text(1 << bit))
    }

    pub(super) fn apply(&mut self, key: &str) -> Option<()> {
        let (tag, args) = key
            .split_once(|c: char| c.is_ascii_whitespace())
            .map_or((key, ""), |(tag, args)| (tag, args.trim_ascii()));
        match tag {
            "#if" | "#unless" => {
                if self.stack.len() >= 8 {
                    return None;
                }
                let test = self.test(args)?;
                let unless = tag == "#unless";
                self.stack.push(Block {
                    parent: self.mask,
                    test,
                    unless,
                    has_else: false,
                });
                self.mask = self.mask.restrict(test, !unless);
            }
            "else" if args.is_empty() => {
                let block = self.stack.last_mut()?;
                if block.has_else {
                    return None;
                }
                block.has_else = true;
                self.mask = block.parent.restrict(block.test, block.unless);
            }
            "/if" | "/unless" if args.is_empty() => {
                let block = self.stack.pop()?;
                if block.unless != (tag == "/unless") {
                    return None;
                }
                self.mask = block.parent;
            }
            _ => return None,
        }
        Some(())
    }
}
