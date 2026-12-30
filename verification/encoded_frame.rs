use super::Budget;
use std::io::Write;

#[test]
fn arbitrary_boundaries_preserve_exact_credit() {
    let payload = b"\\n\\t\\u0000\xc3\xa9";
    for split in 0..=payload.len() {
        for initial in 0..=payload.len() + 1 {
            let mut budget = Budget(initial);
            let mut left = initial;
            for chunk in [&payload[..split], &payload[split..], b"", b"x"] {
                let result = budget.write(chunk);
                if chunk.len() <= left {
                    assert_eq!(result.unwrap(), chunk.len());
                    left -= chunk.len();
                } else {
                    assert!(result.is_err());
                }
                budget.flush().unwrap();
                assert_eq!(budget.0, left);
            }
        }
    }
}

#[test]
fn failed_write_keeps_remaining_bytes() {
    let mut budget = Budget(3);
    assert!(budget.write_all(b"four").is_err());
    budget.write_all(b"abc").unwrap();
    assert!(budget.write_all(b"!").is_err());
    assert_eq!(budget.0, 0);
}
