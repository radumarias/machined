//! Case 2: `put K V ttl SECONDS`.

use crate::crash::crash_states;
use crate::harness::*;
use crate::model::*;
use crate::shared::{beside_load, damages, disk_fails, honest, max_value, old_shapes};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

pub const ALL: &[(&str, fn(&T) -> Check)] = &[
    ("ttl-example", example),
    ("ttl-real-time", real_time),
    ("ttl-every-command", every_command),
    ("ttl-restarts", restarts),
    ("ttl-reboot", reboot),
    ("ttl-clock-back", clock_back),
    ("ttl-clock-1970", clock_1970),
    ("ttl-overwrite", overwrite),
    ("ttl-old-value", old_value),
    ("ttl-compact", compact),
    ("ttl-load", load_lines),
    ("ttl-load-values", load_values),
    ("ttl-cli-values", cli_values),
    ("ttl-bytes", bytes),
    ("ttl-bad-seconds", bad_seconds),
    ("ttl-huge-seconds", huge_seconds),
    ("ttl-long-running", long_running),
    ("ttl-crash", crash_put),
    ("ttl-crash-compact", crash_compact),
    ("ttl-damage", damage),
    ("ttl-diskfail", diskfail),
    ("ttl-old-stores", old_stores),
    ("ttl-large", large),
    ("ttl-lock", lock),
    ("ttl-node", node),
    ("ttl-many", many),
    ("ttl-random", random),
];

const YEAR: i64 = 365 * 86400;

/// A store under a clock that the check can turn.
struct S<'a> {
    t: &'a T<'a>,
    dir: std::path::PathBuf,
    clock: Clock,
}

impl<'a> S<'a> {
    fn new(t: &'a T<'a>) -> Self {
        S { t, dir: t.store(), clock: Clock::new(t) }
    }
    fn on(t: &'a T<'a>, dir: &Path) -> Self {
        S { t, dir: dir.into(), clock: Clock::new(t) }
    }
    fn cmd(&self) -> Cmd<'_> {
        self.t.new_bin(&self.dir).clock(&self.clock)
    }
    fn run(&self, args: &[&str]) -> Out {
        self.cmd().run(args)
    }
    fn at(&self, second: i64) -> &Self {
        self.clock.at(second);
        self
    }
    fn change(&self, args: &[&str]) -> Result<u64, String> {
        self.run(args).ok(&format!("`{}`", short(args.join(" ").as_bytes())))
    }
    fn load(&self, ops: &[Op]) -> Check {
        self.load_lines(&lines(ops), ops.len())
    }
    fn load_lines(&self, lines: &[u8], n: usize) -> Check {
        let out = self.cmd().stdin(lines).run(&["load"]);
        out.no_crash("`load`")?;
        if out.code != Some(0) || out.acks() != n {
            return Err(format!("`load` with the lines {} gives {}", short(lines), out.show()));
        }
        Ok(())
    }
    fn has(&self, when: &str, key: &str, value: &str) -> Check {
        self.run(&["get", key]).prints(&format!("{when}: `get {key}`"), format!("{value}\n").as_bytes())
    }
    fn gone(&self, when: &str, key: &str) -> Check {
        self.run(&["get", key]).nothing(&format!("{when}: `get {key}`"))
    }
    /// Exactly these pairs, for `scan` and for `get` of each.
    fn holds(&self, when: &str, map: &Map) -> Check {
        self.run(&["scan"]).prints(&format!("{when}: `scan`"), &scan(map))
    }
}

fn map(pairs: &[(&str, &str)]) -> Map {
    pairs.iter().map(|(k, v)| (k.as_bytes().to_vec(), v.as_bytes().to_vec())).collect()
}

fn example(t: &T) -> Check {
    let s = S::new(t);
    s.run(&["put", "other", "stays"]).prints("`put`", b"ok 1\n")?;
    s.run(&["put", "session", "anna", "ttl", "1800"]).prints("`put session anna ttl 1800`", b"ok 2\n")?;
    let both = map(&[("other", "stays"), ("session", "anna")]);
    for (second, when) in [(0, "right after `put session anna ttl 1800`"), (900, "after 15 of 30 minutes"), (1780, "20 seconds before the end")] {
        s.at(second).has(when, "session", "anna")?;
        s.holds(when, &both)?;
    }
    for (second, when) in [(1810, "10 seconds after the end"), (3600, "after an hour"), (40 * YEAR, "after 40 years")] {
        s.at(second).gone(when, "session")?;
        s.holds(when, &map(&[("other", "stays")]))?;
        s.has(when, "other", "stays")?;
    }
    Ok(())
}

/// Without any shim.
fn real_time(t: &T) -> Check {
    let mut problem = Ok(());
    // On a busy machine 4 seconds can pass before `get` runs. Then look again.
    for _ in 0..4 {
        let dir = t.store();
        let begin = Instant::now();
        t.new_bin(&dir).run(&["put", "k", "v", "ttl", "4"]).ok("`put k v ttl 4`")?;
        let end = Instant::now();
        problem = t.new_bin(&dir).run(&["get", "k"]).prints("right after `put k v ttl 4`: `get k`", b"v\n");
        if problem.is_err() && begin.elapsed() > Duration::from_millis(2900) {
            continue;
        }
        problem.clone()?;
        std::thread::sleep((end + Duration::from_millis(5100)).saturating_duration_since(Instant::now()));
        t.new_bin(&dir).run(&["get", "k"]).nothing("5 seconds after `put k v ttl 4`: `get k`")?;
        return t.new_bin(&dir).run(&["scan"]).prints("5 seconds after `put k v ttl 4`: `scan`", b"");
    }
    problem
}

fn every_command(t: &T) -> Check {
    for how in ["get", "scan", "del", "compact", "put", "load"] {
        let s = S::new(t);
        s.change(&["put", "k", "v", "ttl", "100"])?;
        s.change(&["put", "other", "1"])?;
        s.at(160);
        let when = format!("a minute after the end, first command `{how}`");
        let mut rest = map(&[("other", "1")]);
        match how {
            "get" => s.gone(&when, "k")?,
            "del" => drop(s.change(&["del", "k"])?),
            "compact" => drop(s.change(&["compact"])?),
            "put" => {
                s.change(&["put", "k", "new"])?;
                rest.insert(b"k".to_vec(), b"new".to_vec());
            }
            "load" => {
                s.load(&[del("k"), put("k", "new"), Op::Compact])?;
                rest.insert(b"k".to_vec(), b"new".to_vec());
            }
            _ => {}
        }
        s.holds(&when, &rest)?;
        s.at(2 * YEAR).holds("two years later", &rest)?;
        s.change(&["compact"])?;
        s.holds("two years later, compacted", &rest)?;
    }
    Ok(())
}

/// The end is a moment, and nothing that happens before it moves it.
fn restarts(t: &T) -> Check {
    let s = S::new(t);
    s.change(&["put", "k", "v", "ttl", "1800"])?;
    for i in 1..=5 {
        s.at(i * 300);
        s.has(&format!("after {} minutes", i * 5), "k", "v")?;
        s.change(&["put", &format!("n{i}"), "1"])?;
        if i % 2 == 0 {
            s.change(&["compact"])?;
        }
    }
    s.at(1780).has("20 seconds before the end, after many restarts", "k", "v")?;
    s.at(1810).gone("10 seconds after the end, after many restarts", "k")
}

fn reboot(t: &T) -> Check {
    let s = S::new(t);
    s.change(&["put", "k", "v", "ttl", "1200"])?;
    s.at(600).has("ten minutes before the end", "k", "v")?;
    s.clock.at_after_reboot(600);
    s.has("after a restart of the machine, ten minutes before the end", "k", "v")?;
    s.clock.at_after_reboot(1180);
    s.has("after a restart of the machine, 20 seconds before the end", "k", "v")?;
    s.clock.at_after_reboot(1210);
    s.gone("after a restart of the machine, 10 seconds after the end", "k")
}

/// Somebody corrects a clock that was an hour or a day ahead.
fn clock_back(t: &T) -> Check {
    for back in [3, 3600, 86400, 20 * YEAR] {
        let s = S::new(t);
        s.change(&["put", "plain", "1"])?;
        s.change(&["put", "k", "v", "ttl", "1800"])?;
        s.clock.set_wall(-back);
        let when = format!("the clock was set back by {back} seconds, right after a `put` with ttl 1800");
        s.has(&when, "k", "v")?;
        s.has(&when, "plain", "1")?;
        s.change(&["put", "new", "2", "ttl", "1000"])?;
        s.has(&when, "new", "2")?;
        s.change(&["compact"])?;
        s.holds(&when, &map(&[("k", "v"), ("new", "2"), ("plain", "1")]))?;
        s.clock.set_wall(-back + 1010);
        s.gone(&format!("{when}; 1010 seconds after another `put` with ttl 1000"), "new")?;
    }
    Ok(())
}

/// Small computers without a battery start in 1970.
fn clock_1970(t: &T) -> Check {
    let s = S::new(t);
    s.clock.set_unix(3);
    let when = "with a clock that says 1970";
    s.change(&["put", "plain", "1"])?;
    s.has(when, "plain", "1")?;
    s.change(&["put", "k", "v", "ttl", "1800"])?;
    s.has(when, "k", "v")?;
    s.change(&["compact"])?;
    s.holds(when, &map(&[("k", "v"), ("plain", "1")]))?;
    s.clock.set_unix(1900);
    s.gone(when, "k")
}

fn overwrite(t: &T) -> Check {
    // (first, second, what is there after 150 seconds, and after 1150)
    type Case<'a> = (&'a str, &'a [Op], Option<&'a str>, Option<&'a str>);
    let cases: &[Case] = &[
        ("a `put` without ttl after one with ttl 100", &[ttl("k", "a", 100), put("k", "b")], Some("b"), Some("b")),
        ("a `put` with ttl 100 after one without", &[put("k", "a"), ttl("k", "b", 100)], None, None),
        ("a `put` with ttl 1000 after one with 100", &[ttl("k", "a", 100), ttl("k", "b", 1000)], Some("b"), None),
        ("a `put` with ttl 100 after one with 1000", &[ttl("k", "a", 1000), ttl("k", "b", 100)], None, None),
        ("`del` after a `put` with ttl", &[ttl("k", "a", 1000), del("k")], None, None),
        ("a `put` after `del` after a `put` with ttl 100", &[ttl("k", "a", 100), del("k"), put("k", "b")], Some("b"), Some("b")),
        ("the same `put` with ttl 100 again, but without", &[ttl("k", "a", 100), put("k", "a")], Some("a"), Some("a")),
    ];
    for (what, ops, later, last) in cases {
        for how in ["one process", "own processes", "compacted between", "compacted after"] {
            let s = S::new(t);
            match how {
                "one process" => s.load(ops)?,
                "compacted between" => s.load(&ops.iter().flat_map(|op| [op.clone(), Op::Compact]).collect::<Vec<_>>())?,
                _ => {
                    for op in *ops {
                        s.load(std::slice::from_ref(op))?;
                    }
                }
            }
            if how == "compacted after" {
                s.change(&["compact"])?;
            }
            for (second, value) in [(150, later), (1150, last)] {
                let when = format!("{what} ({how}), {second} seconds later");
                match value {
                    Some(v) => s.at(second).has(&when, "k", v)?,
                    None => s.at(second).gone(&when, "k")?,
                }
            }
        }
    }
    Ok(())
}

/// When the last value ends, an older one doesn't come back.
fn old_value(t: &T) -> Check {
    for compact_at in [None, Some(0), Some(50), Some(150)] {
        for before in [&[put("k", "old")][..], &[ttl("k", "old", 100_000)], &[put("k", "old"), Op::Compact], &[put("k", "old"), Op::Compact, ttl("k", "x", 9999)]] {
            let s = S::new(t);
            s.load(before)?;
            s.load(&[ttl("k", "new", 100), put("z", "1")])?;
            s.has("before the end", "k", "new")?;
            for second in [0, 50, 150, 300] {
                s.at(second);
                if compact_at == Some(second) {
                    s.change(&["compact"])?;
                }
                if second > 100 {
                    let when = format!("{} seconds after the end of a value that replaced another", second - 100);
                    s.gone(&when, "k")?;
                    s.change(&["put", "z", "2"])?;
                    s.gone(&when, "k")?;
                }
            }
        }
    }
    Ok(())
}

fn compact(t: &T) -> Check {
    let s = S::new(t);
    s.load(&[ttl("soon", "1", 100), ttl("later", "2", 1000), put("never", "3")])?;
    s.at(50);
    for _ in 0..2 {
        s.change(&["compact"])?;
        s.holds("50 seconds later, compacted", &map(&[("later", "2"), ("never", "3"), ("soon", "1")]))?;
    }
    s.at(110).holds("just after the end of one of them", &map(&[("later", "2"), ("never", "3")]))?;
    s.change(&["compact"])?;
    s.at(980).holds("20 seconds before the end of the other", &map(&[("later", "2"), ("never", "3")]))?;
    s.change(&["compact"])?;
    s.at(1010).holds("after the end of both", &map(&[("never", "3")]))?;
    s.change(&["put", "more", "4"])?;
    s.change(&["compact"])?;
    s.at(YEAR).holds("a year later", &map(&[("more", "4"), ("never", "3")]))
}

fn load_lines(t: &T) -> Check {
    let s = S::new(t);
    s.load_lines(b"put session anna ttl 1800\nput plain bob\nput ttl ttl ttl 1800\nput other x ttl 100\nput other y\ncompact\nput last z ttl 1800", 7)?;
    let plain = [("other", "y"), ("plain", "bob")];
    let all = map(&[&plain[..], &[("last", "z"), ("session", "anna"), ("ttl", "ttl")]].concat());
    s.holds("after `load` with ttl lines", &all)?;
    s.at(1780).holds("20 seconds before the end", &all)?;
    s.at(1810).holds("10 seconds after the end", &map(&plain))
}

/// `load` takes a value with spaces today, and these are not the line `put K V ttl SECONDS`.
fn load_values(t: &T) -> Check {
    let s = S::new(t);
    let pairs = [
        ("a", "1 and more"),
        ("b", "ttl"),
        ("c", "ttl 30"),
        ("d", "the ttl is long"),
        ("e", "1 ttl 30 seconds"),
        ("f", "ttl 30 x"),
        ("g", " two  spaces "),
        ("h", ""),
        ("i", "1800"),
        ("j", "x TTL 30"),
        ("k", "attl 30"),
    ];
    for (k, v) in pairs {
        s.load(&[put(k, v)])?;
        s.has("right after the line in `load`", k, v)?;
    }
    s.at(YEAR);
    for (k, v) in pairs {
        s.has("a year after the line in `load`", k, v)?;
    }
    Ok(())
}

/// On the command line the value is one argument, whatever is in it.
fn cli_values(t: &T) -> Check {
    let s = S::new(t);
    let pairs = [("a", "v ttl 5"), ("b", "ttl 5"), ("c", "ttl"), ("d", "x y ttl 5"), ("ttl", "5")];
    for (k, v) in pairs {
        s.change(&["put", k, v])?;
    }
    s.change(&["put", "e", "v ttl 5", "ttl", "1000"])?;
    s.change(&["put", "f", "", "ttl", "1000"])?;
    s.at(900).has("before the end", "e", "v ttl 5")?;
    s.has("before the end", "f", "")?;
    s.at(1060).gone("after the end", "e")?;
    s.gone("after the end", "f")?;
    s.at(YEAR).holds("a year later", &map(&pairs))
}

fn bytes(t: &T) -> Check {
    let s = S::new(t);
    let pairs: &[(&[u8], &[u8])] = &[(b"\xff\xfe", b"\x80\xff"), (b"a b", b" x "), (b"line\nbreak", b"1\n2"), (b"tab\t", b"\t"), ("\u{e9}".as_bytes(), "\u{1f95b}".as_bytes()), (b"-1", b"--")];
    for (k, v) in pairs {
        s.cmd().run_bytes(&[b"put", k, v, b"ttl", b"1000"]).ok("`put` with ttl")?;
    }
    let all: Map = pairs.iter().map(|(k, v)| (k.to_vec(), v.to_vec())).collect();
    for step in ["", "compacted"] {
        s.at(900).holds(&format!("before the end {step}"), &all)?;
        for (k, v) in pairs {
            s.cmd().run_bytes(&[b"get", k]).prints(&format!("before the end: `get` {}", short(k)), &[v, &b"\n"[..]].concat())?;
        }
        s.change(&["compact"])?;
    }
    s.at(1060).holds("after the end", &Map::new())
}

/// What is no number of seconds is refused, and nothing is stored or lost.
fn bad_seconds(t: &T) -> Check {
    let s = S::new(t);
    s.change(&["put", "k", "old"])?;
    for bad in ["abc", "-5", "", "18oo", "ttl", "-9223372036854775808", "0x10", "1e", "ten"] {
        let out = s.run(&["put", "k", "new", "ttl", bad]);
        let what = format!("`put k new ttl {bad:?}`");
        out.no_crash(&what)?;
        if out.code == Some(0) || out.err.is_empty() {
            return Err(format!("{what} gives {}, expected a refusal with a message", out.show()));
        }
        s.has(&format!("after {what}, which was refused"), "k", "old")?;
        s.at(YEAR).has(&format!("a year after {what}, which was refused"), "k", "old")?;
        s.at(0);
    }
    // In `load` this is a value with spaces today, so it may also be stored as it stands.
    for bad in ["abc", "-5", "18oo"] {
        let s = S::new(t);
        s.change(&["put", "k", "old"])?;
        let out = s.cmd().stdin(format!("put k new ttl {bad}\n").as_bytes()).run(&["load"]);
        let what = format!("`load` with the line `put k new ttl {bad}`");
        out.no_crash(&what)?;
        let right = if out.code == Some(0) { format!("new ttl {bad}") } else { "old".into() };
        s.has(&format!("after {what}, which gives {}", out.show()), "k", &right)?;
        s.at(YEAR).has(&format!("a year after {what}"), "k", &right)?;
    }
    // Nothing sure can be said of 0, only that it must do no harm.
    let s = S::new(t);
    s.change(&["put", "other", "1"])?;
    s.run(&["put", "k", "v", "ttl", "0"]).no_crash("`put k v ttl 0`")?;
    s.at(10).gone("ten seconds after `put k v ttl 0`", "k")?;
    s.has("after `put k v ttl 0`", "other", "1")
}

fn huge_seconds(t: &T) -> Check {
    for seconds in [
        "315360000", "2147483648", "4294967295", "4294967296", "4294967396", "9999999999", "18446744074", "100000000000", "9223372036855", "18446744073710",
        "9007199254740993", "9223372036854775000", "9223372036854775807", "9223372036854775808", "18446744073709551614", "18446744073709551615",
        "18446744073709551616", "18446744073709551716", "340282366920938463463374607431768211556", "99999999999999999999999999999999999999999999",
    ] {
        for by_load in [false, true] {
            let s = S::new(t);
            s.change(&["put", "k", "old"])?;
            let out = if by_load {
                s.cmd().stdin(format!("put k new ttl {seconds}\n").as_bytes()).run(&["load"])
            } else {
                s.run(&["put", "k", "new", "ttl", seconds])
            };
            let what = format!("`put k new ttl {seconds}`{}", if by_load { " in `load`" } else { "" });
            out.no_crash(&what)?;
            // Ten years must work. More may be refused.
            if seconds == "315360000" && out.code != Some(0) {
                return Err(format!("{what} (ten years) gives {}", out.show()));
            }
            let mut value = if out.code == Some(0) { "new" } else { "old" };
            let literal = format!("new ttl {seconds}");
            if by_load && out.code == Some(0) && seconds != "315360000" && s.run(&["get", "k"]).out == format!("{literal}\n").as_bytes() {
                // More than the program takes, so today's value with spaces.
                value = &literal;
            }
            s.has(&format!("right after {what}"), "k", value)?;
            s.at(9 * YEAR).has(&format!("9 years after {what}"), "k", value)?;
            s.change(&["compact"])?;
            s.change(&["put", "other", "1"])?;
            s.has(&format!("9 years after {what}, compacted"), "k", value)?;
        }
    }
    Ok(())
}

/// One `load` that runs for a long time.
fn long_running(t: &T) -> Check {
    let s = S::new(t);
    let mut load = s.cmd().start_load();
    load.ask("put early 1 ttl 100")?;
    load.ask("put replaced 1 ttl 100")?;
    load.ask("put replaced 2")?;
    s.at(1000);
    load.ask("put late 1 ttl 1800")?;
    load.ask("compact")?;
    load.ask("put late2 1 ttl 1800")?;
    s.at(1500);
    load.ask("put more 1")?;
    if load.end() != Some(0) {
        return Err("a `load` that runs across the end of a key fails".into());
    }
    let rest = [("more", "1"), ("replaced", "2")];
    let all = map(&[&rest[..], &[("late", "1"), ("late2", "1")]].concat());
    s.holds("after a `load` that ran for 25 minutes", &all)?;
    s.at(2780).holds("20 seconds before the end of keys that a long `load` put late", &all)?;
    s.at(2803).holds("10 seconds after the end of keys that a long `load` put late", &map(&rest))
}

/// `scan` in every state that a crash can leave: now, and after the end of every ttl.
fn crashes(t: &T, s: &S, start: &Files, args: &[&str], before: &[Op], ops: &[Op], now: i64) -> Check {
    s.at(now);
    for crash in crash_states(t, start, args, &lines(ops), Some(&s.clock))? {
        let acks = crash.acks();
        for (second, expired) in [(now, false), (now + 1000, true)] {
            let dir = t.store_of(&crash.files);
            s.at(second);
            let out = t.new_bin(&dir).clock(&s.clock).run(&["scan"]);
            let may_be = |n: usize| scan(&state(&[before, &ops[..n]].concat(), expired));
            let right = [may_be(acks), may_be((acks + 1).min(ops.len()))];
            let what = format!("after a crash in `{}` ({}; {acks} changes acknowledged){}", args[0], crash.when, if expired { ", when every ttl is over," } else { "" });
            out.no_crash(&format!("{what} `scan`"))?;
            if out.code != Some(0) || !right.contains(&out.out) {
                return Err(format!("{what} `scan` gives {}, expected {}", out.show(), short(&right[0])));
            }
            t.drop_dir(&dir);
        }
    }
    Ok(())
}

fn crash_put(t: &T) -> Check {
    let s = S::new(t);
    let before = [put("a", "0"), put("b", "0"), Op::Compact, put("c", "0")];
    let old = read_files(&t.old_store(&lines(&before)));
    let ops = [ttl("a", "1", 600), put("a", "2"), ttl("b", "3", 700), Op::Compact, ttl("c", "4", 600), del("b"), ttl("d", "5", 600)];
    crashes(t, &s, &old, &["load"], &before, &ops, 0)?;
    crashes(t, &s, &Files::new(), &["load"], &[], &ops, 0)
}

fn crash_compact(t: &T) -> Check {
    let s = S::new(t);
    // `gone` is over when `compact` runs, and it hides an older value. `live` goes on.
    s.load(&[put("gone", "old"), ttl("live", "old", 100), Op::Compact, ttl("gone", "x", 100), ttl("live", "y", 1000), put("p", "1")])?;
    let start = read_files(&s.dir);
    let before = [ttl("live", "y", 1000), put("p", "1")];
    crashes(t, &s, &start, &["compact"], &before, &[Op::Compact], 500)
}

fn damage(t: &T) -> Check {
    let s = S::new(t);
    let ops = [put("a", "0"), ttl("a", "1", 1000), put("p", "2"), ttl("b", "3", 1000)];
    s.load(&ops[..2])?;
    let log = read_files(&s.dir);
    s.change(&["compact"])?;
    let compacted = read_files(&s.dir);
    s.load(&ops[2..])?;
    let both = read_files(&s.dir);
    for (shape, files, n) in [("only a log", log, 2), ("only a snapshot", compacted, 2), ("both", both, 4)] {
        for (damage, files) in damages(&files, 1) {
            let dir = t.store_of(&files);
            for (second, expired) in [(300, false), (1300, true)] {
                s.at(second);
                let out = t.new_bin(&dir).clock(&s.clock).run(&["scan"]);
                let when = if expired { "after" } else { "before" };
                honest(&out, &scan(&state(&ops[..n], expired)), &format!("`scan` {when} the end, on a store with ttl keys ({shape}) with {damage}"))?;
            }
            t.drop_dir(&dir);
        }
    }
    Ok(())
}

fn diskfail(t: &T) -> Check {
    let s = S::new(t);
    let before = [put("a", "0"), ttl("b", "0", 5000), Op::Compact, put("c", "0")];
    s.load(&before)?;
    let ops = [ttl("a", "1", 5000), Op::Compact, put("b", "2"), ttl("c", "3", 5000)];
    let right = |acks: usize| {
        let may_be = |n: usize| scan(&state(&[&before[..], &ops[..n]].concat(), false));
        vec![may_be(acks), may_be((acks + 1).min(ops.len()))]
    };
    disk_fails(t, &read_files(&s.dir), &lines(&ops), "load` with ttl lines, `load", Some(&s.clock), &right, ops.len())
}

fn old_stores(t: &T) -> Check {
    for (what, files, before, _) in old_shapes(t) {
        let s = S::on(t, &t.store_of(&files));
        s.change(&["put", "b", "new", "ttl", "1000"]).map_err(|e| format!("on {what}, {e}"))?;
        s.change(&["put", "s", "anna", "ttl", "1000"])?;
        let (mut now, mut then) = (before.clone(), before);
        now.insert(b"b".to_vec(), b"new".to_vec());
        now.insert(b"s".to_vec(), b"anna".to_vec());
        then.remove(&b"b"[..]);
        s.at(900).holds(&format!("{what}, with new ttl keys, before the end"), &now)?;
        s.at(1060).holds(&format!("{what}, with new ttl keys, after the end"), &then)?;
        s.change(&["compact"])?;
        s.at(10 * YEAR).holds(&format!("{what}, with new ttl keys, ten years later"), &then)?;
    }
    Ok(())
}

/// What is accepted can also be compacted, and read again.
fn large(t: &T) -> Check {
    for key in [1, 1024] {
        let k = "k".repeat(key);
        for less in [-1, 0, 1, 2, 4, 7, 8, 9, 10, 12, 16, 17, 20, 24, 28, 32, 1000] {
            let value = "v".repeat((max_value(key) as i64 - less) as usize);
            let s = S::new(t);
            s.change(&["put", "a", "1"])?;
            let out = s.cmd().stdin(&lines(&[ttl(&k, &value, 1000)])).run(&["load"]);
            let what = format!("a value of {} bytes with a key of {key} and a ttl", value.len());
            out.no_crash(&format!("`load` with {what}"))?;
            let there = out.code == Some(0);
            if !there && less == 1000 {
                return Err(format!("{what} is refused: {}", out.show()));
            }
            let mut all = map(&[("a", "1")]);
            if there {
                all.insert(k.clone().into(), value.into());
            }
            s.holds(&format!("after {what}"), &all)?;
            s.change(&["compact"]).map_err(|e| format!("with {what}, {e}"))?;
            s.holds(&format!("after {what}, compacted"), &all)?;
            s.change(&["put", "b", "1"])?;
            s.at(1060).holds(&format!("after the end of {what}"), &map(&[("a", "1"), ("b", "1")]))?;
        }
    }
    Ok(())
}

fn lock(t: &T) -> Check {
    beside_load(t, &["put", "x", "y", "ttl", "1000"], |_, _| Ok(()))
}

/// Only the node may write in its folder, with a ttl or without.
fn node(t: &T) -> Check {
    let dir = t.old_store(b"put a 1\nput b 2\n");
    std::fs::write(dir.join("raft"), "").unwrap();
    let before = read_files(&dir);
    let out = t.new_bin(&dir).run(&["put", "a", "x", "ttl", "1000"]);
    out.no_crash("`put` with ttl")?;
    if out.code != Some(3) || read_files(&dir)["wal"] != before["wal"] {
        return Err(format!("`put a x ttl 1000` in the folder of a node gives {}, but like `put` without ttl it must be refused there", out.show()));
    }
    Ok(())
}

fn many(t: &T) -> Check {
    let s = S::new(t);
    let ops: Vec<Op> = (0..6000).map(|i| if i % 3 == 0 { put(&format!("p{i}"), "1") } else { ttl(&format!("t{i}"), "1", 1000 + (i % 7) * 100) }).collect();
    s.load(&ops)?;
    s.at(900).holds("6000 keys, before the first end", &state(&ops, false))?;
    let some: Vec<Op> = ops.iter().filter(|op| !matches!(op, Op::Ttl(_, _, s) if *s <= 1300)).cloned().collect();
    s.at(1360).holds("6000 keys, after the end of some", &state(&some, false))?;
    s.change(&["compact"])?;
    s.holds("6000 keys, after the end of some, compacted", &state(&some, false))?;
    s.at(1700).holds("6000 keys, after the end of all with a ttl", &state(&ops, true))
}

/// Long random use against a simple model. Ends are at x50 seconds and the clock stands at
/// x00, so that a slow machine makes no difference.
fn random(t: &T) -> Check {
    for seed in 1..=6 {
        let mut rng = Rng(seed * 15_485_863);
        let s = S::new(t);
        let mut model: BTreeMap<String, (String, i64)> = BTreeMap::new();
        let mut now = 0;
        let mut story = vec![];
        for step in 0..60 {
            let mut input = vec![];
            let n = if rng.below(3) == 0 { 1 + rng.below(8) } else { 1 };
            for _ in 0..n {
                let key = format!("k{}", rng.below(5));
                let value = format!("v{step} {}", rng.below(100)).replace(' ', if rng.below(2) == 0 { "" } else { "_" });
                match rng.below(8) {
                    0 | 1 => {
                        input.push(format!("put {key} {value}"));
                        model.insert(key, (value, i64::MAX));
                    }
                    2..=5 => {
                        let seconds = 50 + 100 * rng.below(8) as i64;
                        input.push(format!("put {key} {value} ttl {seconds}"));
                        model.insert(key, (value, now + seconds));
                    }
                    6 => {
                        input.push(format!("del {key}"));
                        model.remove(&key);
                    }
                    _ => input.push("compact".into()),
                }
            }
            story.push(format!("at {now}: {}", input.join(", ")));
            s.at(now);
            if n == 1 {
                s.change(&input[0].split(' ').collect::<Vec<_>>())?;
            } else {
                s.load_lines((input.join("\n") + "\n").as_bytes(), n)?;
            }
            now += 100 * rng.below(3) as i64;
            s.at(now);
            let there: Map = model.iter().filter(|(_, (_, end))| *end > now).map(|(k, (v, _))| (k.clone().into(), v.clone().into())).collect();
            s.holds("random use", &there).map_err(|e| format!("{e}, at second {now}; the last steps: {}", story[story.len().saturating_sub(6)..].join("; ")))?;
        }
    }
    let _ = std::io::stdout().flush();
    Ok(())
}
