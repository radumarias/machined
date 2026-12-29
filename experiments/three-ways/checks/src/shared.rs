//! What the program promises today, and must still keep.

use crate::crash::*;
use crate::harness::*;
use crate::model::*;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

pub const ALL: &[(&str, fn(&T) -> Check)] = &[
    ("old-commands", old_commands),
    ("old-random", old_random),
    ("old-limits", old_limits),
    ("old-stores", old_stores),
    ("old-damage", old_damage),
    ("old-crash", old_crash),
    ("old-diskfail", old_diskfail),
    ("old-repair", old_repair),
    ("old-ttl", old_ttl),
    ("old-kill", old_kill),
    ("old-lock", old_lock),
    ("old-node", old_node),
    ("old-big", old_big),
];

/// Runs the same on both programs, each in its own folder.
pub fn same(t: &T, new: &Path, old: &Path, args: &[&[u8]], stdin: Option<&[u8]>) -> Check {
    let run = |cmd: Cmd| if let Some(s) = stdin { cmd.stdin(s).run_bytes(args) } else { cmd.run_bytes(args) };
    let (n, o) = (run(t.new_bin(new)), run(t.old_bin(old)));
    let what = format!(
        "`{}`{}",
        args.iter().map(|a| short(a)).collect::<Vec<_>>().join(" "),
        stdin.map(|s| format!(" with the lines {}", short(s))).unwrap_or_default()
    );
    n.no_crash(&what)?;
    if (n.code, &n.out) != (o.code, &o.out) {
        return Err(format!("{what} gives {}, the old program gives {}", n.show(), o.show()));
    }
    if n.err.is_empty() && !o.err.is_empty() {
        return Err(format!("{what} fails without a message, the old program says {}", short(o.err.as_bytes())));
    }
    Ok(())
}

fn old_commands(t: &T) -> Check {
    let (new, old) = (t.store(), t.store());
    let long = "k".repeat(1024);
    let too_long = "k".repeat(1025);
    let args: &[&[&str]] = &[
        &[], &["nonsense"], &["scan"], &["get", "a"], &["put", "b", "2"], &["put", "a", "1 and more"], &["get", "a"], &["scan"],
        &["compact"], &["del", "b"], &["del", "b"], &["del", "never"], &["get", "b"], &["scan"], &["put", "", "x"], &["get", ""],
        &["put", "empty", ""], &["get", "empty"], &["put", "a", "line\nbreak\ttab"], &["get", "a"], &["scan"],
        &["put", "a b", " x "], &["get", "a b"], &["put", &long, "v"], &["get", &long], &["put", &too_long, "v"], &["get", &too_long],
        &["put", "ttl", "ttl"], &["put", "count", "count"], &["put", "repair", "repair"], &["get", "ttl"], &["get", "count"], &["del", "count"],
        &["put", "a"], &["put"], &["put", "a", "b", "c"], &["get"], &["get", "a", "b"], &["del"], &["del", "a", "b"],
        &["PUT", "a", "b"], &["compact"], &["scan"], &["put", "last", "1"], &["scan"], &["node", "x", "y"],
        &["count"], &["count", "a"], &["count", ""], &["count", "nothing"], &["count", "a", "b"], &["repair"], &["repair", "x"], &["repair"],
        &["put", "s", "x", "ttl", "100000"], &["get", "s"], &["put", "s", "y", "ttl", "0"], &["put", "s", "y", "ttl", "+5"], &["put", "s", "y", "ttl", "x"],
        &["put", "s", "y", "ttl"], &["put", "s", "y", "TTL", "5"], &["put", "s", "v ttl 5"], &["get", "s"], &["put", "s", "y", "ttl", "1000000001"], &["scan"],
        &["put", "backup", "backup"], &["get", "backup"], &["count", "backup"], &["del", "backup"], &["scan"],
    ];
    for a in args {
        let a: Vec<&[u8]> = a.iter().map(|a| a.as_bytes()).collect();
        same(t, &new, &old, &a, None)?;
    }
    for lines in [
        &b"put a 1\nput b two words\ndel a\ncompact\nput c 3\n"[..], b"put a 1", b"", b"put  x\n", b"put a \n", b"put a\tb c\td\n", b"put a b \n",
        b"put a b\r\n", b"put a  b  c \n", b"put \xff\xfe \x00\x01\x80\n", b"put ttl ttl\n", b"put k ttl\n", b"put count 5\ndel count\n", b"put d 1\ndel a b\nput e 1\n",
        b"put d 1\n\nput e 1\n", b"put d 1\nput k\n", b"get a\n", b"scan\n", b"compact now\n", b"compact\ncompact\n", b" put a b\n", b"PUT a b\n", b"put a 1\ndel zzz\n",
        b"put k v ttl 100000\nput l v w ttl 100000\n", b"put k v ttl 0\n", b"put k v ttl x\n", b"put k ttl 5\n", b"put k v ttl \n", b"count\n", b"repair\n",
    ] {
        same(t, &new, &old, &[b"load"], Some(lines))?;
        same(t, &new, &old, &[b"scan"], None)?;
    }
    // Wrong usage must not depend on whether there is a store.
    let (new, old) = (t.store(), t.store());
    same(t, &new, &old, &[b"nonsense"], None)
}

fn random_word(rng: &mut Rng, max: usize, no_space: bool) -> Vec<u8> {
    let n = rng.below(max + 1);
    let mut w: Vec<u8> = (0..n)
        .map(|_| match rng.below(4) {
            0 => *rng.pick(b"ab"),
            1 => *rng.pick(b"\t\r\xff\xc3\x01"),
            2 if !no_space => b' ',
            _ => rng.below(256) as u8,
        })
        .collect();
    w.retain(|b| *b != b'\n' && *b != 0 && (*b != b' ' || !no_space));
    w
}

fn old_random(t: &T) -> Check {
    for seed in 1..=4 {
        let mut rng = Rng(seed * 7919);
        let (new, old) = (t.store(), t.store());
        for _ in 0..40 {
            let key = |rng: &mut Rng| [&b"k"[..], &random_word(rng, 2, true)].concat();
            match rng.below(7) {
                0 | 1 => {
                    let (k, v) = (key(&mut rng), random_word(&mut rng, 40, false));
                    same(t, &new, &old, &[b"put", &k, &v], None)?;
                }
                2 => {
                    let k = key(&mut rng);
                    same(t, &new, &old, &[b"del", &k], None)?;
                }
                3 => {
                    let k = key(&mut rng);
                    same(t, &new, &old, &[b"get", &k], None)?;
                }
                4 => same(t, &new, &old, &[b"compact"], None)?,
                5 => same(t, &new, &old, &[b"scan"], None)?,
                _ => {
                    let ops: Vec<Op> = (0..rng.below(12))
                        .map(|_| match rng.below(8) {
                            0 => Op::Compact,
                            1 | 2 => Op::Del(key(&mut rng)),
                            _ => Op::Put(key(&mut rng), random_word(&mut rng, 40, false)),
                        })
                        .collect();
                    same(t, &new, &old, &[b"load"], Some(&lines(&ops)))?;
                }
            }
        }
        same(t, &new, &old, &[b"scan"], None)?;
    }
    Ok(())
}

/// The largest value that fits with a key of this length.
pub fn max_value(key: usize) -> usize {
    (1 << 20) - 19 - key
}

fn old_limits(t: &T) -> Check {
    for (key, extra) in [(1, 0), (1024, 0), (1, 1), (1025, -1000), (1024, 1), (1, 1 << 20)] {
        let (new, old) = (t.store(), t.store());
        let value = "v".repeat((max_value(key) as i64 + extra) as usize);
        let line = format!("put a 1\nput {} {value}\nput b 2\n", "k".repeat(key));
        same(t, &new, &old, &[b"load"], Some(line.as_bytes()))?;
        same(t, &new, &old, &[b"compact"], None)?;
        same(t, &new, &old, &[b"scan"], None)?;
    }
    Ok(())
}

/// Folders as the old program can leave them, with what `scan` prints for each.
pub fn old_shapes(t: &T) -> Vec<(&'static str, Files, Map, u64)> {
    let first = [put("a", "1"), put("b", "two\nlines"), put("a", "3"), del("b"), put("c", ""), put("d", "4 ")];
    let second = [put("b", "5"), del("d"), put("e", "\u{e9}")];
    let all: Vec<Op> = first.iter().chain(&second).cloned().collect();
    // `load` can't take a line break in a value.
    let make = |dir: &Path, ops: &[Op]| {
        for op in ops {
            match op {
                Op::Put(k, v) => drop(t.old_bin(dir).run_bytes(&[b"put", k, v])),
                Op::Del(k) => drop(t.old_bin(dir).run_bytes(&[b"del", k])),
                _ => drop(t.old_bin(dir).run(&["compact"])),
            }
        }
        read_files(dir)
    };
    let ending = [&first[..], &[ttl("e", "for long", 100_000_000), Op::Compact, ttl("f", "", 100_000_000), put("g", "7")]].concat();
    let dir = t.old_store(&lines(&[&[put("a", "1")], &ending[3..]].concat()));
    let ending = (read_files(&dir), state(&[&[put("a", "1")], &ending[3..]].concat(), false));
    let dir = t.store();
    let one = make(&dir, &first);
    let one_done = make(&dir, &[Op::Compact]);
    let both = make(&dir, &second);
    let both_done = make(&dir, &[Op::Compact]);
    let logged = make(&t.store(), &all);

    let mut torn = both.clone();
    torn.get_mut("wal").unwrap().extend(&record(10, Some((b"torn", b"write")))[..20]);
    let mut unsynced = both.clone();
    unsynced.get_mut("wal").unwrap().extend(record(10, Some((b"whole", b"write"))));
    let mut whole = state(&all, false);
    whole.insert(b"whole".to_vec(), b"write".to_vec());
    let mut in_compact = both.clone();
    in_compact.insert("snapshot".into(), both_done["snapshot"].clone());
    let mut in_compact2 = in_compact.clone();
    in_compact2.insert("wal".into(), vec![]);
    let mut leftover = both.clone();
    leftover.insert("store.tmp".into(), both_done["snapshot"][..30].to_vec());
    vec![
        ("a store with only a log", one, state(&first, false), 6),
        ("a store right after `compact`", one_done, state(&first, false), 6),
        ("a store with a snapshot and a log", both, state(&all, false), 9),
        ("a store that was compacted twice", both_done, state(&all, false), 9),
        ("a store with a longer log", logged, state(&all, false), 9),
        ("a store with a write that a crash cut off", torn, state(&all, false), 9),
        ("a store with a last write that was not noted as synced", unsynced, whole, 10),
        ("a store after a crash in `compact`", in_compact, state(&all, false), 9),
        ("a store after a crash late in `compact`", in_compact2, state(&all, false), 9),
        ("a store after a crash early in `compact`", leftover, state(&all, false), 9),
        ("a store with keys that end some day", ending.0, ending.1, 7),
    ]
}

fn old_stores(t: &T) -> Check {
    for (what, files, map, last) in old_shapes(t) {
        for first in ["scan", "put", "compact"] {
            let dir = t.store_of(&files);
            let mut map = map.clone();
            let mut seq = last;
            match first {
                "put" => {
                    seq += 1;
                    map.insert(b"new".to_vec(), b"n".to_vec());
                    t.new_bin(&dir).run(&["put", "new", "n"]).prints(&format!("`put` on {what}"), format!("ok {seq}\n").as_bytes())?;
                }
                "compact" => t.new_bin(&dir).run(&["compact"]).prints(&format!("`compact` on {what}"), format!("ok {seq}\n").as_bytes())?,
                _ => {}
            }
            t.new_bin(&dir).run(&["scan"]).prints(&format!("`scan` on {what}"), &scan(&map))?;
            t.new_bin(&dir).run(&["del", "a"]).prints(&format!("`del` on {what}"), format!("ok {}\n", seq + 1).as_bytes())?;
            map.remove(&b"a"[..]);
            t.new_bin(&dir).run(&["compact"]).prints(&format!("`compact` on {what}"), format!("ok {}\n", seq + 1).as_bytes())?;
            t.new_bin(&dir).run(&["scan"]).prints(&format!("`scan` on {what}, changed and compacted"), &scan(&map))?;
            t.drop_dir(&dir);
        }
    }
    Ok(())
}

/// One byte changed, or the end cut off, in every place of every file.
pub fn damages(files: &Files, step: usize) -> Vec<(String, Files)> {
    let mut all = vec![];
    for (name, data) in files {
        for i in (0..data.len()).step_by(step) {
            for flip in [1 << (i % 8), 0xff] {
                let mut f = files.clone();
                f.get_mut(name).unwrap()[i] ^= flip;
                all.push((format!("byte {i} of `{name}` changed"), f));
            }
            let mut f = files.clone();
            f.get_mut(name).unwrap().truncate(i);
            all.push((format!("`{name}` cut off after {i} bytes"), f));
        }
    }
    all
}

/// Damage is reported, or it did no harm. Nothing is ever just gone.
fn old_damage(t: &T) -> Check {
    for (what, files, map, _) in old_shapes(t).into_iter().skip(2).step_by(2).take(2) {
        for (damage, files) in damages(&files, 1) {
            let dir = t.store_of(&files);
            let out = t.new_bin(&dir).run(&["scan"]);
            honest(&out, &scan(&map), &format!("`scan` on {what} with {damage}"))?;
            if out.code == Some(3) {
                let left = read_files(&dir);
                if files.iter().any(|(name, data)| left.get(name) != Some(data)) {
                    return Err(format!("`scan` on {what} with {damage} reports the damage, but also changes the files"));
                }
                let out = t.new_bin(&dir).run(&["put", "x", "y"]);
                if out.code != Some(3) {
                    return Err(format!("`put` on {what} with {damage} gives {}, but `scan` says that it is damaged", out.show()));
                }
            }
            t.drop_dir(&dir);
        }
    }
    Ok(())
}

/// The right answer, or exit code 3 and no answer.
pub fn honest(out: &Out, right: &[u8], what: &str) -> Check {
    out.no_crash(what)?;
    if out.code == Some(3) {
        if out.err.is_empty() || !out.out.is_empty() {
            return Err(format!("{what} gives {}, expected a message and no answer", out.show()));
        }
        return Ok(());
    }
    if out.code == Some(0) && out.out == right {
        return Ok(());
    }
    Err(format!("{what} gives {}, expected exit code 3 or {}", out.show(), short(right)))
}

fn old_crash(t: &T) -> Check {
    let before = [put("a", "0"), put("b", "0"), Op::Compact, put("c", "0")];
    let dir = t.old_store(&lines(&before));
    let ops = [put("a", "1"), del("b"), Op::Compact, put("b", "2"), del("a"), put("c", "3"), Op::Compact];
    for (start, before) in [(read_files(&dir), &before[..]), (Files::new(), &[])] {
        for crash in crash_states(t, &start, &["load"], &lines(&ops))? {
            let dir = t.store_of(&crash.files);
            let out = t.new_bin(&dir).run(&["scan"]);
            let acks = crash.acks();
            let may_be = |n: usize| scan(&state(&[before, &ops[..n]].concat(), false));
            let right = [may_be(acks), may_be((acks + 1).min(ops.len()))];
            out.no_crash(&format!("`scan` after a crash in `load` ({})", crash.when))?;
            if out.code != Some(0) || !right.contains(&out.out) {
                return Err(format!(
                    "after a crash in `load` ({}; {acks} lines acknowledged) `scan` gives {}, expected {}",
                    crash.when, out.show(), short(&right[0])
                ));
            }
            t.drop_dir(&dir);
        }
    }
    Ok(())
}

fn old_diskfail(t: &T) -> Check {
    let before = [put("a", "0"), put("b", "0"), Op::Compact, put("c", "0")];
    let ops = [put("a", "1"), Op::Compact, put("b", "2"), del("c")];
    let start = read_files(&t.old_store(&lines(&before)));
    disk_fails(t, &start, &lines(&ops), "load", &|acks| {
        let may_be = |n: usize| scan(&state(&[&before[..], &ops[..n]].concat(), false));
        vec![may_be(acks), may_be((acks + 1).min(ops.len()))]
    }, ops.len())
}

/// Every single disk call of `load` fails once, and the disk gets full at every call. What
/// was acknowledged must be there when the disk works again.
fn disk_fails(t: &T, start: &Files, lines: &[u8], what: &str, right: &dyn Fn(usize) -> Vec<Vec<u8>>, all: usize) -> Check {
    for (how, words) in [("eio", "fails"), ("full", "finds the disk full")] {
        for n in 1..400 {
            let dir = t.store_of(start);
            let trace = t.path("trace");
            let out = t.new_bin(&dir).stdin(lines).trace(&trace).fail(format!("{n}:{how}")).run(&["load"]);
            let what = format!("`{what}` when its disk call {n} {words}");
            out.no_crash(&what)?;
            let hit = failed(&trace);
            let _ = std::fs::remove_file(&trace);
            if out.code == Some(0) && out.acks() != all {
                return Err(format!("{what} says it is fine but acknowledges only {} of {all} lines", out.acks()));
            }
            let after = t.new_bin(&dir).run(&["scan"]);
            after.no_crash("`scan`")?;
            let right = right(out.acks());
            if after.code != Some(0) || !right.contains(&after.out) {
                return Err(format!("{what} acknowledges {} lines, and `scan` later gives {}, expected {}", out.acks(), after.show(), short(&right[0])));
            }
            t.drop_dir(&dir);
            if !hit {
                break;
            }
        }
    }
    Ok(())
}

/// `repair` says and leaves the same as the old program, for damage in every fifth place.
fn old_repair(t: &T) -> Check {
    for (what, files, _, _) in old_shapes(t).into_iter().skip(2).step_by(8) {
        for (damage, files) in damages(&files, 5) {
            let (new, old) = (t.store_of(&files), t.store_of(&files));
            for args in [&[&b"repair"[..]][..], &[b"scan"], &[b"put", b"x", b"y"], &[b"repair"]] {
                same(t, &new, &old, args, None).map_err(|e| format!("{what} with {damage}: {e}"))?;
            }
            let (n, o) = (read_files(&new), read_files(&old));
            if let Some(name) = o.keys().find(|name| name.contains(".damaged-") && n.get(*name) != o.get(*name)) {
                return Err(format!("{what} with {damage}: `repair` doesn't leave `{name}` as the old program does"));
            }
            t.drop_dir(&new);
            t.drop_dir(&old);
        }
    }
    Ok(())
}

/// Keys end when they did.
fn old_ttl(t: &T) -> Check {
    let clock = Clock::new(t);
    let (new, old) = (t.store(), t.store());
    let both = |args: &[&str], stdin: &[u8]| -> Check {
        let run = |cmd: Cmd| cmd.clock(&clock).stdin(stdin).run(args);
        let (n, o) = (run(t.new_bin(&new)), run(t.old_bin(&old)));
        n.no_crash(args[0])?;
        if (n.code, &n.out) != (o.code, &o.out) {
            return Err(format!("`{}` on keys that end gives {}, the old program gives {}", args.join(" "), n.show(), o.show()));
        }
        Ok(())
    };
    both(&["load"], b"put a 1\nput b 1\nput a 2 ttl 100\nput c 3 ttl 1000\ncompact\nput d 4 ttl 100\nput b 5 ttl 1000\n")?;
    for second in [0, 80, 110, 980, 1010] {
        clock.at(second);
        for args in [&["scan"][..], &["count"], &["get", "a"], &["get", "b"], &["repair"], &["compact"], &["scan"]] {
            both(args, b"")?;
        }
    }
    Ok(())
}

fn old_kill(t: &T) -> Check {
    let dir = t.store();
    let mut from = 0;
    for round in 0..6 {
        let mut load = t.new_bin(&dir).start_load();
        let mut stdin = load.stdin.take().unwrap();
        let feeder = std::thread::spawn(move || {
            for i in from + 1.. {
                let more = if i % 10 == 0 { "compact\n" } else { "" };
                if write!(stdin, "put k{i} v{i}\n{more}").is_err() {
                    break;
                }
            }
        });
        let mut acked = from;
        for _ in 0..40 + round * 13 {
            acked = number(&load.answers.recv_timeout(STUCK).map_err(|_| "`load` stopped answering")?)?;
        }
        load.kill();
        for line in load.answers.iter() {
            acked = number(&line).unwrap_or(acked);
        }
        feeder.join().unwrap();
        let out = t.new_bin(&dir).run(&["scan"]);
        let there = out.out.iter().filter(|b| **b == b'\n').count() as u64;
        let map: Map = (1..=there).map(|i| (format!("k{i}").into(), format!("v{i}").into())).collect();
        if there < acked {
            return Err(format!("after `kill -9`, {there} of {acked} acknowledged writes are there ({})", out.show()));
        }
        out.prints("`scan` after `kill -9`", &scan(&map))?;
        from = there;
    }
    Ok(())
}

fn number(line: &str) -> Result<u64, String> {
    line.strip_prefix("ok ").and_then(|n| n.parse().ok()).ok_or_else(|| format!("`load` answered {line:?}"))
}

/// While one process has the store, no other may harm it.
fn old_lock(t: &T) -> Check {
    beside_load(t, &["put", "x", "y"], |_, _| Ok(()))?;
    beside_load(t, &["compact"], |_, _| Ok(()))?;
    beside_load(t, &["scan"], |_, _| Ok(()))
}

/// Stops a running `load` before each of its disk calls in turn, and runs a command at that
/// moment. Then `load` goes on, and must end well with all of its writes there.
fn beside_stopped_load(t: &T, args: &[&str]) -> Check {
    let before = [put("a", "0"), Op::Compact, put("b", "0")];
    let ops = [put("a", "1"), put("c", "1"), del("b"), Op::Compact, put("d", "1")];
    let start = read_files(&t.old_store(&lines(&before)));
    let mut right = state(&[&before[..], &ops].concat(), false);
    for n in 1..200 {
        let dir = t.store_of(&start);
        let mut load = t.new_bin(&dir).stdin(&lines(&ops)).fail(format!("{n}:stop")).spawn(&["load"]);
        let begin = Instant::now();
        while !halted(&load) && begin.elapsed() < STUCK {
            std::thread::sleep(Duration::from_micros(200));
        }
        let ended = load.try_wait().unwrap().is_some();
        let what = format!("`{}` while a `load` is before its disk call {n}", args.join(" "));
        let mut command = t.new_bin(&dir).spawn(args);
        // A command may also wait until the store is free.
        let begin = Instant::now();
        while command.try_wait().unwrap().is_none() && begin.elapsed() < Duration::from_millis(400) {
            std::thread::sleep(Duration::from_micros(200));
        }
        go_on(&load);
        let (load, out) = (finish(load, "`load`"), finish(command, &what));
        let (load, out) = (load?, out?);
        out.no_crash(&what)?;
        if !matches!(out.code, Some(0 | 3)) {
            return Err(format!("{what} gives {}", out.show()));
        }
        if load.code != Some(0) || load.acks() != ops.len() {
            return Err(format!("{what} makes `load` give {}", load.show()));
        }
        if args[0] == "put" {
            // It may have come through before or after `load`.
            right.remove(args[1].as_bytes());
            if out.code == Some(0) {
                right.insert(args[1].into(), args[2].into());
            }
        }
        t.new_bin(&dir).run(&["scan"]).prints(&format!("after {what}: `scan`"), &scan(&right))?;
        t.drop_dir(&dir);
        if ended {
            return Ok(());
        }
    }
    Ok(())
}

/// Runs a command again and again while `load` writes. It may refuse, but what `load`
/// acknowledges must all be there in the end. `look` gets the lines acknowledged before.
fn beside_load(t: &T, args: &[&str], look: impl Fn(&Out, usize) -> Check) -> Check {
    beside_stopped_load(t, args)?;
    let what = format!("`{}` beside a running `load`", args.join(" "));
    let dir = t.store();
    let mut load = t.new_bin(&dir).start_load();
    let mut done = 0;
    let mut waiting = None;
    // `before`: the lines acknowledged when it started, if it did not wait.
    let judge = |out: Out, before: Option<usize>| {
        out.no_crash(&what)?;
        if !matches!(out.code, Some(0 | 3)) {
            return Err(format!("{what} gives {}", out.show()));
        }
        before.map_or(Ok(()), |before| look(&out, before))
    };
    for round in 0..12 {
        done += 1;
        load.ask(&format!("put k{done:03} v")).map_err(|e| format!("{what}: {e}"))?;
        // Some lines are on their way during the command.
        for i in 1..=20 {
            writeln!(load.stdin.as_mut().unwrap(), "put k{:03} v", done + i).map_err(|e| format!("{what} ends `load`: {e}"))?;
        }
        let mut command = t.new_bin(&dir).spawn(args);
        let begin = Instant::now();
        while command.try_wait().unwrap().is_none() && begin.elapsed() < Duration::from_millis(1000) {
            std::thread::sleep(Duration::from_micros(200));
        }
        if command.try_wait().unwrap().is_none() {
            // It waits until the store is free, or the machine is slow. Then `load` has to end first.
            waiting = Some(command);
        } else {
            judge(finish(command, &what)?, Some(done))?;
        }
        for _ in 1..=20 {
            let line = load.answers.recv_timeout(STUCK).map_err(|_| format!("{what} stops `load`"))?;
            if !line.starts_with("ok ") {
                return Err(format!("{what} makes `load` answer {line:?}"));
            }
        }
        done += 20;
        if waiting.is_some() {
            break;
        }
        if round % 4 == 3 {
            load.ask("compact")?;
        }
    }
    if load.end() != Some(0) {
        return Err(format!("{what} makes `load` fail"));
    }
    if let Some(command) = waiting {
        judge(finish(command, &what)?, None)?;
    }
    let out = t.new_bin(&dir).run(&["scan"]);
    let there = out.out.split(|b| *b == b'\n').filter(|l| l.starts_with(b"k")).count();
    if out.code != Some(0) || there != done {
        return Err(format!("after {what}, only {there} of {done} acknowledged writes are there ({})", out.show()));
    }
    Ok(())
}

fn old_node(t: &T) -> Check {
    // Somebody else can take a free port before the node does, so a second and a third try is fair.
    let mut last = Ok(());
    for _ in 0..3 {
        last = one_node(t);
        if last.is_ok() {
            break;
        }
    }
    last
}

pub struct RunningNode {
    child: std::process::Child,
    addr: String,
}

impl RunningNode {
    pub fn start(t: &T, dir: &Path) -> Self {
        let addr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        let nowhere = std::process::Stdio::null;
        let child = std::process::Command::new(&t.env.new).arg(dir).args(["node", "0", &addr]).stdin(nowhere()).stdout(nowhere()).stderr(nowhere()).spawn().unwrap();
        RunningNode { child, addr }
    }
    pub fn ask(&self, line: &str) -> Option<String> {
        use std::io::BufRead;
        let mut c = TcpStream::connect(&self.addr).ok()?;
        c.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        writeln!(c, "{line}").ok()?;
        let mut answer = String::new();
        std::io::BufReader::new(c).read_line(&mut answer).ok()?;
        Some(answer.trim_end().into())
    }
    /// The first write, as soon as it works.
    pub fn first(&self, line: &str) -> Option<String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if let Some(a) = self.ask(line).filter(|a| a.starts_with("ok ")) {
                return Some(a);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }
}

impl Drop for RunningNode {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn one_node(t: &T) -> Check {
    let dir = t.store();
    let node = RunningNode::start(t, &dir);
    let ask = |line: &str| node.ask(line);
    let answers = [node.first("put a 1 2"), ask("get a"), ask("put b 3").map(|a| a[..2].into()), ask("del b").map(|a| a[..2].into()), ask("get b")];
    drop(node);
    let expected = ["ok 1", "value 1 2", "ok", "ok", "none"].map(|a| Some(a.to_string()));
    if answers != expected {
        return Err(format!("a single node answers {answers:?}, expected {expected:?}"));
    }
    t.new_bin(&dir).run(&["scan"]).prints("`scan` in the folder of a stopped node", b"a\t1 2\n")?;
    let before = read_files(&dir);
    for args in [&["put", "x", "y"][..], &["del", "a"]] {
        let out = t.new_bin(&dir).run(args);
        if out.code != Some(3) || read_files(&dir)["wal"] != before["wal"] {
            return Err(format!("`{}` in the folder of a node gives {}, but only the node may write there", args.join(" "), out.show()));
        }
    }
    Ok(())
}

/// A pair for a big store.
pub fn pair(n: u64) -> (Vec<u8>, Vec<u8>) {
    (format!("key-{:07}", n * 7 % 1_000_003).into(), format!("value {n} with some more text").into())
}

fn old_big(t: &T) -> Check {
    let mut files = big_store(150_000, 50_000, pair);
    // And one with the largest value there is.
    let log = files.get_mut("wal").unwrap();
    let max = vec![b'v'; max_value(1)];
    log.extend(record(200_001, Some((b"m", &max))));
    let dir = t.store_of(&files);
    let mut map: Map = (1..=200_000).map(pair).collect();
    map.insert(b"m".to_vec(), max);
    t.new_bin(&dir).run(&["put", "new", "1"]).prints("`put` on a store with 200000 keys", b"ok 200002\n")?;
    map.insert(b"new".to_vec(), b"1".to_vec());
    let right = scan(&map);
    let all = t.new_bin(&dir).run(&["scan"]);
    if all.code != Some(0) || all.out != right {
        return Err(format!("`scan` on a store with 200000 keys gives {} bytes, expected {}: {}", all.out.len(), right.len(), all.show()));
    }
    t.new_bin(&dir).run(&["compact"]).prints("`compact` on a store with 200000 keys", b"ok 200002\n")?;
    let all = t.new_bin(&dir).run(&["scan"]);
    if all.code != Some(0) || all.out != right {
        return Err("`scan` after `compact` on a store with 200000 keys prints something else than before".into());
    }
    Ok(())
}
