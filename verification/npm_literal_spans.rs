//! Independent direct source range-boundary candidate; no parser,
//! lookup, authorization, or symbolic variable-length string claim.
#![forbid(unsafe_code)]
#[path = "../src/providers/npm_literal_preview/splice.rs"]
mod splice;

fn check_bounds(offset: usize, start: usize, end: usize, len: usize) {
    let actual = splice::checked_span(offset, start, end, len);
    let prefix = start.checked_sub(offset);
    let width = end.checked_sub(start);
    let suffix = len.checked_sub(end);
    let expected = prefix.is_some()
        && width.is_some_and(|n| n != 0)
        && suffix.is_some();
    assert_eq!(actual, expected);
    if actual {
        let p = prefix.unwrap();
        let w = width.unwrap();
        let s = suffix.unwrap();
        assert_eq!(offset.checked_add(p), Some(start));
        assert_eq!(start.checked_add(w), Some(end));
        assert_eq!(end.checked_add(s), Some(len));
        assert_eq!(p.checked_add(w).and_then(|v|v.checked_add(s)),
                   len.checked_sub(offset));
    }
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn npm_literal_splice_checked_span_bounds() {
    check_bounds(kani::any(), kani::any(), kani::any(), kani::any());
}

fn reference_two(source: &str, a: (usize,usize), b: (usize,usize)) -> Option<String> {
    if a.0 >= a.1 || a.1 > b.0 || b.0 >= b.1 || b.1 > source.len() {
        return None;
    }
    let bytes=source.as_bytes();
    // Independent UTF-8 validity per segment, including replaced bytes.
    let parts=[&bytes[..a.0],&bytes[a.0..a.1],&bytes[a.1..b.0],
        &bytes[b.0..b.1],&bytes[b.1..]];
    let mut checked=Vec::new();
    for part in parts { checked.push(std::str::from_utf8(part).ok()?); }
    Some(format!("{}x{}long{}",checked[0],checked[2],checked[4]))
}
#[test]
fn concrete_every_fixed_utf8_span_pair() {
    let source="α-A-B-ω";
    for a in 0..=source.len()+1 {
        for b in 0..=source.len()+1 {
            for c in 0..=source.len()+1 {
                for d in 0..=source.len()+1 {
                    assert_eq!(splice::reconstruct(source,&[(a..b,"x"),(c..d,"long")]),
                        reference_two(source,(a,b),(c,d)));
                }
            }
        }
    }
    for offset in [0,1,usize::MAX] {
        for start in [0,1,usize::MAX] {
            for end in [0,1,usize::MAX] {
                for len in [0,1,usize::MAX] {
                    check_bounds(offset,start,end,len);
                }
            }
        }
    }
}
