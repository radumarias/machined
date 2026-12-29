//! Case 1: `count` and `count PREFIX`.

use crate::crash::crash_states;
use crate::harness::*;
use crate::model::*;
use crate::shared::{beside_load, damages, max_value, old_shapes, pair};
use std::path::Path;

pub const ALL: &[(&str, fn(&T) -> Check)] = &[
    ("count-example", example),
    ("count-empty", empty),
    ("count-none", none),
    ("count-prefix", prefix),
    ("count-bytes", bytes),
    ("count-lines", line_breaks),
    ("count-long", long),
    ("count-changes", changes),
    ("count-random", random),
    ("count-readonly", readonly),
    ("count-old-stores", old),
    ("count-damage", damage),
    ("count-crash", after_crash),
    ("count-big", big),
    ("count-lock", lock),
    ("count-node", node),
    ("count-names", names),
    ("count-full-stdout", full_stdout),
];

fn count(t: &T, dir: &Path, prefix: Option<&[u8]>) -> (String, Out) {
    let cmd = t.new_bin(dir);
    match prefix {
        None => ("`count`".into(), cmd.run(&["count"])),
        Some(p) => (format!("`count` with the prefix {}", short(p)), cmd.run_bytes(&[b"count", p])),
    }
}

/// The number as digits, with or without spaces around it. For 0, exit code 1 is fine too,
/// as `get` and `grep` do it for nothing.
fn is(t: &T, dir: &Path, prefix: Option<&[u8]>, expected: usize) -> Check {
    let (what, out) = count(t, dir, prefix);
    out.no_crash(&what)?;
    let number: Option<usize> = std::str::from_utf8(&out.out).ok().and_then(|s| s.trim().parse().ok());
    let code = out.code == Some(0) || (expected == 0 && out.code == Some(1));
    if !code || number != Some(expected) {
        return Err(format!("{what} gives {}, expected {expected}", out.show()));
    }
    Ok(())
}

fn load(t: &T, dir: &Path, ops: &[Op]) -> Check {
    let out = t.new_bin(dir).stdin(&lines(ops)).run(&["load"]);
    if out.code != Some(0) || out.acks() != ops.len() {
        return Err(format!("`load` gives {}", out.show()));
    }
    Ok(())
}

fn example(t: &T) -> Check {
    let dir = t.store();
    for key in ["milk", "milkshake", "eggs"] {
        t.new_bin(&dir).run(&["put", key, "1"]).ok("`put`")?;
    }
    is(t, &dir, None, 3)?;
    is(t, &dir, Some(b"milk"), 2)?;
    is(t, &dir, Some(b"milks"), 1)?;
    is(t, &dir, Some(b"eggs"), 1)
}

fn empty(t: &T) -> Check {
    let dir = t.store();
    std::fs::create_dir_all(&dir).unwrap();
    is(t, &dir, None, 0)?;
    is(t, &dir, Some(b"a"), 0)?;
    load(t, &dir, &[put("a", "1"), del("a")])?;
    is(t, &dir, None, 0)?;
    load(t, &dir, &[Op::Compact])?;
    is(t, &dir, None, 0)?;
    // A folder that doesn't exist: 0 as `scan` treats it, or a refusal.
    let (what, out) = count(t, &t.store(), None);
    out.no_crash(&what)?;
    if out.code == Some(0) && out.out.trim_ascii() != b"0" {
        return Err(format!("{what} on a folder that doesn't exist gives {}", out.show()));
    }
    Ok(())
}

fn none(t: &T) -> Check {
    let dir = t.store();
    load(t, &dir, &[put("b", "1"), put("milk", "1"), put("d", "a")])?;
    for p in ["a", "c", "e", "milks", "ilk", "MILK", "1"] {
        is(t, &dir, Some(p.as_bytes()), 0)?;
    }
    Ok(())
}

fn prefix(t: &T) -> Check {
    let dir = t.store();
    let ops: Vec<Op> = ["a", "aa", "aab", "ab", "b", "a b", "a*", "ab.c", "abc", "B", "ba", "user:1", "user:2", "user;1", "users"].iter().map(|k| put(k, "aa")).collect();
    for op in &ops {
        // Not with `load`, where a key ends at a space.
        let Op::Put(k, v) = op else { continue };
        t.new_bin(&dir).run_bytes(&[b"put", k, v]).ok("`put`")?;
    }
    let map = state(&ops, false);
    for compacted in [false, true] {
        for p in ["a", "aa", "aab", "aabb", "ab", "b", "ba", "a ", "a*", "ab.", "user:", "user", "users", "B", "-", ".*", "aZ"] {
            is(t, &dir, Some(p.as_bytes()), map.keys().filter(|k| k.starts_with(p.as_bytes())).count())?;
        }
        // Every key starts with nothing. Refusing that is fine, a wrong number is not.
        let (what, out) = count(t, &dir, Some(b""));
        out.no_crash(&what)?;
        if out.code == Some(0) || !out.out.is_empty() {
            is(t, &dir, Some(b""), map.len())?;
        }
        if !compacted {
            load(t, &dir, &[Op::Compact])?;
        }
    }
    Ok(())
}

fn bytes(t: &T) -> Check {
    let dir = t.store();
    let keys: &[&[u8]] = &[
        b"\xff", b"\xff\xff", b"\xff\xff\xff", b"\xff\xfe", b"\xfe", b"\xfe\xff", b"a\xff", b"a\xff\xff1", b"b", b"a", b"a\x01", b"\x01",
        "\u{e9}t\u{e9}".as_bytes(), "\u{e8}re".as_bytes(), "e\u{301}".as_bytes(), "\u{1f95b}".as_bytes(), b"\xef\xbf\xbd", b"\t", b"a\tb", b"\r",
    ];
    for key in keys {
        t.new_bin(&dir).run_bytes(&[b"put", key, b"1"]).ok("`put`")?;
    }
    is(t, &dir, None, keys.len())?;
    for p in keys.iter().chain(&[&b"\xf0"[..], b"\xc3", "\u{e9}".as_bytes(), b"\xfd", b"\xff\xff\xff\xff"]) {
        is(t, &dir, Some(p), keys.iter().filter(|k| k.starts_with(p)).count())?;
    }
    Ok(())
}

fn line_breaks(t: &T) -> Check {
    let dir = t.store();
    for (k, v) in [("a", "1\n2\n3\n"), ("b\nb", "x"), ("c", ""), ("d", "a\tb\na\tc"), ("\n", "\n"), ("\n\n", "")] {
        t.new_bin(&dir).run(&["put", k, v]).ok("`put`")?;
    }
    is(t, &dir, None, 6)?;
    is(t, &dir, Some(b"a"), 1)?;
    is(t, &dir, Some(b"b"), 1)?;
    is(t, &dir, Some(b"\n"), 2)
}

fn long(t: &T) -> Check {
    let dir = t.store();
    let k = "k".repeat(1024);
    let value = "v".repeat(max_value(1024));
    load(t, &dir, &[put(&k, &value), put(&k[..1023], ""), put("k", "1"), put("z", &value)])?;
    is(t, &dir, None, 4)?;
    is(t, &dir, Some(b"k"), 3)?;
    is(t, &dir, Some(&k.as_bytes()[..1023]), 2)?;
    is(t, &dir, Some(k.as_bytes()), 1)?;
    // No key can start with this one. Refusing it is fine.
    for n in [1025, 100_000] {
        let p = "k".repeat(n);
        let (what, out) = count(t, &dir, Some(p.as_bytes()));
        out.no_crash(&what)?;
        if out.code == Some(0) || !out.out.is_empty() {
            is(t, &dir, Some(p.as_bytes()), 0)?;
        }
    }
    Ok(())
}

fn changes(t: &T) -> Check {
    let dir = t.store();
    let steps: &[(&[&str], usize, usize)] = &[
        (&["put", "a1", "1"], 1, 1),
        (&["put", "a1", "2"], 1, 1),
        (&["put", "a1", "2"], 1, 1),
        (&["put", "a2", ""], 2, 2),
        (&["put", "b", "1"], 3, 2),
        (&["compact"], 3, 2),
        (&["put", "a1", "3"], 3, 2),
        (&["del", "a1"], 2, 1),
        (&["del", "a1"], 2, 1),
        (&["del", "never"], 2, 1),
        (&["put", "a1", "4"], 3, 2),
        (&["del", "b"], 2, 2),
        (&["compact"], 2, 2),
        (&["compact"], 2, 2),
        (&["del", "a2"], 1, 1),
        (&["put", "c", "1"], 2, 1),
    ];
    for (i, (args, all, a)) in steps.iter().enumerate() {
        t.new_bin(&dir).run(args).ok(&format!("`{}`", args.join(" ")))?;
        for (p, n) in [(None, *all), (Some(&b"a"[..]), *a)] {
            is(t, &dir, p, n).map_err(|e| format!("after step {} (`{}`) {e}", i + 1, args.join(" ")))?;
        }
    }
    Ok(())
}

fn random(t: &T) -> Check {
    for seed in 1..=3 {
        let mut rng = Rng(seed * 104_729);
        let dir = t.store();
        let mut all = vec![];
        for _ in 0..12 {
            let word = |rng: &mut Rng, least: usize| -> Vec<u8> { (0..least + rng.below(4)).map(|_| *rng.pick(b"ab\xff\x00\xfe")).collect() };
            let ops: Vec<Op> = (0..1 + rng.below(40))
                .map(|_| match rng.below(10) {
                    0 => Op::Compact,
                    1..=3 => Op::Del(word(&mut rng, 1)),
                    _ => Op::Put(word(&mut rng, 1), word(&mut rng, 0)),
                })
                .collect();
            load(t, &dir, &ops)?;
            all.extend(ops);
            let map = state(&all, false);
            is(t, &dir, None, map.len())?;
            for _ in 0..6 {
                let mut p = word(&mut rng, 1);
                p.retain(|b| *b != 0);
                if !p.is_empty() {
                    is(t, &dir, Some(&p), map.keys().filter(|k| k.starts_with(&p)).count())?;
                }
            }
        }
    }
    Ok(())
}

/// Counting is a question, so nothing is different after it.
fn readonly(t: &T) -> Check {
    for (what, files, map, last) in old_shapes(t) {
        let dir = t.store_of(&files);
        for _ in 0..3 {
            is(t, &dir, None, map.len())?;
            is(t, &dir, Some(b"a"), 1)?;
        }
        t.new_bin(&dir).run(&["scan"]).prints(&format!("`scan` after `count` on {what}"), &scan(&map))?;
        t.new_bin(&dir).run(&["put", "z", "1"]).prints(&format!("`put` after `count` on {what}"), format!("ok {}\n", last + 1).as_bytes())?;
    }
    Ok(())
}

fn old(t: &T) -> Check {
    for (what, files, map, _) in old_shapes(t) {
        is(t, &t.store_of(&files), None, map.len()).map_err(|e| format!("on {what}, {e}"))?;
        let b = map.keys().filter(|k| k.starts_with(b"b")).count();
        is(t, &t.store_of(&files), Some(b"b"), b).map_err(|e| format!("on {what}, {e}"))?;
    }
    Ok(())
}

fn damage(t: &T) -> Check {
    let dir = t.old_store(&lines(&[put("a", "1"), put("b", "2"), Op::Compact, put("c", "3"), del("a"), put("b", "4")]));
    for (damage, files) in damages(&read_files(&dir), 1) {
        let dir = t.store_of(&files);
        for (p, right) in [(None, 2), (Some(&b"b"[..]), 1)] {
            let (what, out) = count(t, &dir, p);
            if out.code != Some(3) || !out.out.is_empty() || out.err.is_empty() {
                is(t, &dir, p, right).map_err(|_| format!("{what} with {damage} gives {}, expected exit code 3 and no number", out.show()))?;
            }
        }
        t.drop_dir(&dir);
    }
    Ok(())
}

fn after_crash(t: &T) -> Check {
    let start = read_files(&t.old_store(&lines(&[put("a", "0"), Op::Compact, put("c", "0")])));
    let ops = [put("a2", "1"), del("c"), Op::Compact, put("b", "2"), put("a2", "3"), Op::Compact];
    let sizes = [2, 3, 2, 2, 3, 3, 3];
    for crash in crash_states(t, &start, &["load"], &lines(&ops), None)? {
        let dir = t.store_of(&crash.files);
        let acks = crash.acks();
        let (a, b) = (sizes[acks], sizes[(acks + 1).min(ops.len())]);
        if let Err(e) = is(t, &dir, None, a) {
            is(t, &dir, None, b).map_err(|_| format!("after a crash in `load` ({}; {acks} lines acknowledged) {e}", crash.when))?;
        }
        t.drop_dir(&dir);
    }
    Ok(())
}

fn big(t: &T) -> Check {
    let dir = t.store_of(&big_store(250_000, 50_000, pair));
    is(t, &dir, None, 300_000)?;
    let right = (1..=300_000).filter(|n| pair(*n).0.starts_with(b"key-00")).count();
    is(t, &dir, Some(b"key-00"), right)
}

fn lock(t: &T) -> Check {
    beside_load(t, &["count"], |out, before| {
        let n: Option<usize> = std::str::from_utf8(&out.out).ok().and_then(|s| s.trim().parse().ok());
        match out.code {
            Some(3) if out.out.is_empty() => Ok(()),
            Some(0) if n.is_some_and(|n| (before..=before + 20).contains(&n)) => Ok(()),
            _ => Err(format!("`count` beside a running `load` gives {}, with {before} keys there and 20 on their way", out.show())),
        }
    })
}

/// `scan` and `get` work in the folder of a stopped node, so counting does too.
fn node(t: &T) -> Check {
    let dir = t.old_store(b"put a 1\nput b 2\n");
    // What makes a folder a node's is that this file exists.
    std::fs::write(dir.join("raft"), "").unwrap();
    is(t, &dir, None, 2)?;
    is(t, &dir, Some(b"b"), 1)
}

fn names(t: &T) -> Check {
    let dir = t.store();
    t.new_bin(&dir).run(&["put", "count", "5"]).prints("`put count 5`", b"ok 1\n")?;
    t.new_bin(&dir).stdin(b"put counter count\ndel nothing\n").run(&["load"]).prints("`load`", b"ok 2\nok 3\n")?;
    t.new_bin(&dir).run(&["get", "count"]).prints("`get count`", b"5\n")?;
    is(t, &dir, Some(b"count"), 2)?;
    is(t, &dir, Some(b"counter"), 1)?;
    t.new_bin(&dir).run(&["del", "count"]).prints("`del count`", b"ok 4\n")?;
    is(t, &dir, Some(b"count"), 1)
}

fn full_stdout(t: &T) -> Check {
    let dir = t.old_store(b"put a 1\n");
    let full = std::fs::File::options().write(true).open("/dev/full").unwrap();
    let out = t.new_bin(&dir).run_to(&[b"count"], full.into());
    if out.code == Some(0) {
        return Err("`count` can't write its number (the disk of the output file is full) and still says that all is fine".into());
    }
    Ok(())
}
