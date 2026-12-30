//! Compile update flag tests once. A mask on each part selects its render paths.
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

struct Block {
    parent: u8,
    unless: bool,
    has_else: bool,
}

pub(super) struct Conditions {
    stack: Vec<Block>,
    pub(super) mask: u8,
}

impl Conditions {
    pub(super) fn new() -> Self {
        Self {
            stack: Vec::new(),
            mask: ALL,
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.stack.is_empty()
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
                let test = predicate(args)?;
                let unless = tag == "#unless";
                self.stack.push(Block {
                    parent: self.mask,
                    unless,
                    has_else: false,
                });
                self.mask &= if unless { !test } else { test };
            }
            "else" if args.is_empty() => {
                let block = self.stack.last_mut()?;
                if block.has_else {
                    return None;
                }
                block.has_else = true;
                self.mask = block.parent & !self.mask;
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
