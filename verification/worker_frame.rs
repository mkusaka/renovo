use super::{SandboxError, worker_input_bytes};

#[test]
fn utf8_payloads_charge_both_byte_lengths() {
    assert_eq!(worker_input_bytes("☕", None), Ok(3));
    assert_eq!(worker_input_bytes("a", Some("")), Ok(1));
    assert_eq!(worker_input_bytes("☕", Some("🍎!")), Ok(8));
}

#[test]
fn reject_invalid_bytes_even_after_a_valid_prefix() {
    let denied = Err(SandboxError::InvalidWorkspace);
    assert_eq!(worker_input_bytes("", Some("file")), denied);
    for text in ["\0a", "b\0c", "d\0"] {
        assert_eq!(worker_input_bytes(text, Some("ok")), denied);
        assert_eq!(worker_input_bytes("ok", Some(text)), denied);
    }
}

#[test]
fn limits_are_independent_and_inclusive() {
    const LIMIT: usize = 8 * 1024 * 1024;
    let mut text = "é".repeat(LIMIT / 2);
    assert_eq!(worker_input_bytes(&text, Some(&text)), Ok(2 * LIMIT));
    text.push('x');
    let denied = Err(SandboxError::InvalidWorkspace);
    assert_eq!(worker_input_bytes(&text, None), denied);
    assert_eq!(worker_input_bytes("a", Some(&text)), denied);
}
