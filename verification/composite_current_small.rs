//! Supplemental bounded/direct current selection proofs: fixed sizes and
//! separately fixed strategies avoid treating prior timeouts as successes.
#![forbid(unsafe_code)]
#[path = "../src/planner/operations/composite/release_metadata/package_manager/selection.rs"]
mod pm;
#[path = "../src/planner/operations/composite/release_metadata/peer_engine/current.rs"]
mod peer;
#[path = "../src/planner/operations/composite/release_metadata/condition.rs"]
mod release;

use release::{Strategy, current};

fn check_pm_four(flags: [bool;4]) {
    assert_eq!(pm::select(&[]), None);
    assert_eq!(pm::select(&flags[..1]), Some((0, flags[0])));
    assert_eq!(pm::select(&flags[..2]), Some(if !flags[1] { (1,false) } else if !flags[0] { (0,false) } else { (1,true) }));
    assert_eq!(pm::select(&flags[..3]), Some(if !flags[2] { (2,false) } else if !flags[1] { (1,false) } else if !flags[0] { (0,false) } else { (2,true) }));
    assert_eq!(pm::select(&flags), Some(if !flags[3] { (3,false) } else if !flags[2] { (2,false) } else if !flags[1] { (1,false) } else if !flags[0] { (0,false) } else { (3,true) }));
}
fn check_release_bump(locked:u64, rank:u64, exact:bool, matching:bool, deprecated:bool, cap:Option<u64>) {
    let rows=[(rank,matching,deprecated)];
    let expected=if exact && rank==locked { Some(locked) } else if matching {Some(rank)} else {None};
    assert_eq!(current(&locked,exact,Strategy::Bump,cap.as_ref(),&rows),expected);
}
fn check_release_pin(locked:u64, rank:u64, exact:bool, matching:bool, deprecated:bool, cap:Option<u64>) {
    let rows=[(rank,matching,deprecated)];
    let expected=if exact && rank==locked { Some(locked) } else if matching && !deprecated {Some(rank)} else {Some(locked)};
    assert_eq!(current(&locked,exact,Strategy::Pin,cap.as_ref(),&rows),expected);
}
fn check_release_replace(locked:u64, rank:u64, exact:bool, matching:bool, deprecated:bool, cap:Option<u64>) {
    let rows=[(rank,matching,deprecated)];
    let expected=if exact && rank==locked { Some(locked) }
        else if matching && !deprecated {Some(rank)}
        else if exact {Some(locked)}
        else if matching {Some(rank)} else {None};
    assert_eq!(current(&locked,exact,Strategy::Replace,cap.as_ref(),&rows),expected);
}
fn check_release_empty(locked:u64, exact:bool, cap:Option<u64>) {
    let rows: [(u64,bool,bool);0]=[];
    assert_eq!(current(&locked,exact,Strategy::Pin,cap.as_ref(),&rows),Some(locked));
    assert_eq!(current(&locked,exact,Strategy::UpdateLockfile,cap.as_ref(),&rows),Some(locked));
    assert_eq!(current(&locked,exact,Strategy::Bump,cap.as_ref(),&rows),None);
    assert_eq!(current(&locked,exact,Strategy::Replace,cap.as_ref(),&rows),exact.then_some(locked));
}
fn peer_pass(ranks:[u8;2], visible:[bool;2], cap:Option<u8>, maximum:bool)->Option<u8>{
    if visible[0] != visible[1] { return Some(if visible[0] {ranks[0]} else {ranks[1]}); }
    match [visible[0] && cap.is_none_or(|v|ranks[0]<=v), visible[1] && cap.is_none_or(|v|ranks[1]<=v)] {
        [false,false] => None,
        [true,false] => Some(ranks[0]),
        [false,true] => Some(ranks[1]),
        [true,true] => Some(if maximum {ranks[0].max(ranks[1])} else {ranks[0].min(ranks[1])}),
    }
}
fn check_peer_two(rows:[(u8,bool,bool);2], cap:Option<u8>, maximum:bool) {
    let ranks=[rows[0].0,rows[1].0];
    let visible=[rows[0].1,rows[1].1];
    let clean=[visible[0]&&!rows[0].2,visible[1]&&!rows[1].2];
    let expected=peer_pass(ranks,clean,cap,maximum).or_else(||peer_pass(ranks,visible,cap,maximum));
    let choice=if maximum {peer::Choice::Maximum} else {peer::Choice::Minimum};
    let actual=peer::unlocked_current(choice,cap.as_ref(),&rows);
    assert_eq!(actual,expected);
    if let Some(rank)=actual {assert!((visible[0]&&rank==ranks[0])||(visible[1]&&rank==ranks[1]));}
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn pm_select_fixed_four_prefixes() { check_pm_four(kani::any()); }
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn release_current_one_bump_fullwidth() { check_release_bump(kani::any(),kani::any(),kani::any(),kani::any(),kani::any(),kani::any()); }
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn release_current_one_pin_fullwidth() { check_release_pin(kani::any(),kani::any(),kani::any(),kani::any(),kani::any(),kani::any()); }
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn release_current_one_replace_fullwidth() { check_release_replace(kani::any(),kani::any(),kani::any(),kani::any(),kani::any(),kani::any()); }
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn release_current_empty_fullwidth() { check_release_empty(kani::any(),kani::any(),kani::any()); }
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn peer_current_two_fixed_u8() { check_peer_two(kani::any(),kani::any(),kani::any()); }
#[test]
fn concrete_small_current_cases() {
    for mask in 0..16u8 {
        check_pm_four([mask&1!=0,mask&2!=0,mask&4!=0,mask&8!=0]);
        for locked in [0,1,u64::MAX] {
            for rank in [0,1,u64::MAX] {
                for cap in [None,Some(0),Some(u64::MAX)] {
                    check_release_bump(locked,rank,mask&1!=0,mask&2!=0,mask&4!=0,cap);
                    check_release_pin(locked,rank,mask&1!=0,mask&2!=0,mask&4!=0,cap);
                    check_release_replace(locked,rank,mask&1!=0,mask&2!=0,mask&4!=0,cap);
                    check_release_empty(locked,mask&1!=0,cap);
                }
            }
        }
        for rank0 in [0,1,255] {
            for rank1 in [0,1,255] {
                for cap in [None,Some(0),Some(255)] {
                    let rows=[(rank0,mask&1!=0,mask&2!=0),(rank1,mask&4!=0,mask&8!=0)];
                    for maximum in [false,true] { check_peer_two(rows,cap,maximum); }
                }
            }
        }
    }
}
