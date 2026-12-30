//! Encoding helpers accept a single string field. No dynamic helper calls.
use base64::{Engine, engine::general_purpose::STANDARD};

pub(super) enum Encoding {
    Component,
    Base64,
}

impl Encoding {
    pub(super) fn append(&self, value: &str, output: &mut String) -> Result<(), String> {
        const LIMIT: usize = 4096;
        let available = LIMIT.saturating_sub(output.len());
        // Both encoders only expand, so bounded input also bounds the length scan.
        if value.len() > available {
            return Err("group name exceeds limit".into());
        }
        match self {
            Self::Base64 => {
                if base64::encoded_len(value.len(), true).is_none_or(|len| len > available) {
                    return Err("group name exceeds limit".into());
                }
                STANDARD.encode_string(value, output);
            }
            Self::Component => {
                // ECMAScript encodeURIComponent percent-escapes UTF-8 bytes.
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                for byte in value.bytes() {
                    if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
                        if output.len() == LIMIT {
                            return Err("group name exceeds limit".into());
                        }
                        output.push(char::from(byte));
                    } else {
                        if output.len() > LIMIT - 3 {
                            return Err("group name exceeds limit".into());
                        }
                        output.push('%');
                        output.push(char::from(HEX[usize::from(byte >> 4)]));
                        output.push(char::from(HEX[usize::from(byte & 15)]));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Encoding::{Base64, Component};

    #[test]
    fn encode_utf8_and_preserve_ecmascript_punctuation() {
        let mut result = String::from("part ");
        Component.append("\u{e9}/+-=!_~*'()", &mut result).unwrap();
        assert_eq!(result, "part %C3%A9%2F%2B-%3D!_~*'()");
        Base64.append("@org/kit", &mut result).unwrap();
        assert_eq!(result, "part %C3%A9%2F%2B-%3D!_~*'()QG9yZy9raXQ=");
    }

    #[test]
    fn enforce_encoded_limit_including_prefix() {
        let mut result = String::from("x");
        Component.append(&"/".repeat(1365), &mut result).unwrap();
        assert_eq!(result.len(), 4096);
        assert!(Component.append("a", &mut result).is_err());
        result.clear();
        Base64.append(&"a".repeat(3071), &mut result).unwrap();
        assert_eq!(result.len(), 4096);
        assert!(Base64.append("b", &mut result).is_err());
        result.clear();
        assert!(Component.append(&"/".repeat(1366), &mut result).is_err());
        assert!(Base64.append(&"a".repeat(3073), &mut result).is_err());
    }
}
