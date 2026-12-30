//! Compile update flag tests once. A mask on each part selects its render paths.
const MAJOR: u8 = 1;
const MINOR: u8 = 2;
const PATCH: u8 = 4;
const OTHER: u8 = 8;
const ALL: u8 = MAJOR | MINOR | PATCH | OTHER;

pub(super) fn bit(kind: &str) -> u8 {
    match kind {
        "major" => MAJOR,
        "minor" => MINOR,
        "patch" => PATCH,
        _ => OTHER,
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
        let mut words = key.split_ascii_whitespace();
        match words.next()? {
            tag @ ("#if" | "#unless") => {
                if self.stack.len() >= 8 {
                    return None;
                }
                let test = match words.next()? {
                    "isMajor" => MAJOR,
                    "isMinor" => MINOR,
                    "isPatch" => PATCH,
                    _ => return None,
                };
                let unless = tag == "#unless";
                self.stack.push(Block {
                    parent: self.mask,
                    unless,
                    has_else: false,
                });
                self.mask &= if unless { !test } else { test };
            }
            "else" => {
                let block = self.stack.last_mut()?;
                if block.has_else {
                    return None;
                }
                block.has_else = true;
                self.mask = block.parent & !self.mask;
            }
            tag @ ("/if" | "/unless") => {
                let block = self.stack.pop()?;
                if block.unless != (tag == "/unless") {
                    return None;
                }
                self.mask = block.parent;
            }
            _ => return None,
        }
        words.next().is_none().then_some(())
    }
}
