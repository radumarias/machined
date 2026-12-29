//! Example tests for the flags of one node. Rules F1, F2, F5 and F7. What a node does with the
//! lines `flag` and `flags` is in `e2e_nodes.rs`.
use minikv::flags::{Flag, Flags, Unknown};

// rule: F1 v1, F5 v1
#[test]
fn f1_a_new_node_has_every_flag_off() {
    let flags = Flags::new();
    assert!(!flags.is_on(Flag::NewSend));
    assert_eq!(flags.list(), [("new-send", false)]);
}

// rule: F2 v1, F5 v1
#[test]
fn f2_a_switch_does_what_it_says_also_twice() {
    let mut flags = Flags::new();
    let other = Flags::new();
    for on in [true, true, false, false, true] {
        flags.switch("new-send", on).unwrap();
        assert_eq!(flags.is_on(Flag::NewSend), on);
        assert_eq!(flags.list(), [("new-send", on)]);
    }
    assert!(!other.is_on(Flag::NewSend), "F2: the flags of another node changed");
}

// rule: F7 v1
#[test]
fn f7_a_wrong_name_switches_nothing() {
    let mut flags = Flags::new();
    flags.switch("new-send", true).unwrap();
    for name in ["new-sned", "", "NEW-SEND", "new-send ", "new", "NewSend"] {
        for on in [true, false] {
            assert!(matches!(flags.switch(name, on), Err(Unknown { .. })), "F7: {name:?} was taken");
        }
    }
    assert_eq!(flags.list(), [("new-send", true)]);
}
