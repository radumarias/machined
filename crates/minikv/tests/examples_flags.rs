//! Example tests for the flags of one node. Rules F1, F2, F5 and F7, with made-up flags, because
//! `minikv` has none. What a node does with the lines `flag` and `flags` is in `e2e_nodes.rs`.
use minikv::flags::{Flags, Unknown, NAMES};

fn two() -> Flags {
    Flags::made_up(&["test-b", "test-a"])
}

// rule: F1 v1, F5 v2
#[test]
fn f1_a_new_node_has_every_flag_off() {
    assert_eq!(two().list(), [("test-a", false), ("test-b", false)]);
    assert!(!two().is_on("test-a") && !two().is_on("test-b"));
    assert_eq!(Flags::new().list(), NAMES.map(|name| (name, false)));
}

// rule: F2 v1, F5 v2
#[test]
fn f2_a_switch_does_what_it_says_also_twice() {
    let mut flags = two();
    let other = two();
    for on in [true, true, false, false, true] {
        flags.switch("test-b", on).unwrap();
        assert_eq!(flags.is_on("test-b"), on);
        assert_eq!(flags.list(), [("test-a", false), ("test-b", on)], "F2: only this one");
    }
    assert!(!other.is_on("test-b"), "F2: the flags of another node changed");
}

// rule: F7 v1
#[test]
fn f7_a_wrong_name_switches_nothing() {
    let mut flags = two();
    flags.switch("test-a", true).unwrap();
    for name in ["tset-a", "", "TEST-A", "test-a ", "test", "TestA", "new-send"] {
        for on in [true, false] {
            assert!(matches!(flags.switch(name, on), Err(Unknown { .. })), "F7: {name:?} was taken");
        }
        assert!(!flags.is_on(name));
    }
    assert_eq!(flags.list(), [("test-a", true), ("test-b", false)]);
}
