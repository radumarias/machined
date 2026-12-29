//! Case 3: `repair`.
//!
//! The stores that get damaged are made by the old program, so their files are the ones of
//! today, and a check knows which write is in which bytes.

use crate::crash::{crash_states, failed};
use crate::harness::*;
use crate::model::*;
use crate::shared::{beside_load, damages, honest, max_value, old_shapes, pair};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

pub const ALL: &[(&str, fn(&T) -> Check)] = &[
    ("repair-example", example),
    ("repair-log-bytes", log_bytes),
    ("repair-log-cut", log_cut),
    ("repair-after-snapshot", after_snapshot),
    ("repair-note", note),
    ("repair-snapshot", snapshot),
    ("repair-missing", missing),
    ("repair-two-places", two_places),
    ("repair-odd-log", odd_log),
    ("repair-in-compact", in_compact),
    ("repair-healthy", healthy),
    ("repair-leftovers", leftovers),
    ("repair-twice", twice),
    ("repair-again", again),
    ("repair-then-use", then_use),
    ("repair-new-store", new_store),
    ("repair-crash", crash),
    ("repair-diskfail", diskfail),
    ("repair-unreadable", unreadable),
    ("repair-lock", lock),
    ("repair-large", large),
    ("repair-big", big),
];

fn ten() -> [Op; 10] {
    [put("a", "1"), put("b", "2"), put("a", "3"), del("b"), put("c", "4 four"), put("b", "5"), put("a", "6"), del("c"), put("d", ""), put("c", "8")]
}

/// Ten writes: in the log, or the first four in a snapshot.
fn store(t: &T, in_snapshot: bool) -> Files {
    let ops = ten();
    let lines = if in_snapshot { lines(&[&ops[..4], &[Op::Compact], &ops[4..]].concat()) } else { lines(&ops) };
    read_files(&t.old_store(&lines))
}

/// Where each write of a log ends.
fn ends(log: &[u8]) -> Vec<usize> {
    let mut at = 0;
    let mut ends = vec![];
    while at < log.len() {
        at += 8 + u32::from_le_bytes(log[at..at + 4].try_into().unwrap()) as usize;
        ends.push(at);
    }
    assert_eq!(at, log.len());
    ends
}

fn with(files: &Files, name: &str, change: impl FnOnce(&mut Vec<u8>)) -> Files {
    let mut files = files.clone();
    change(files.get_mut(name).unwrap());
    files
}

/// The byte in the middle of write `n`, counted from 1 in this log.
fn hit(files: &Files, n: usize) -> Files {
    let ends = ends(&files["wal"]);
    let from = if n == 1 { 0 } else { ends[n - 2] };
    with(files, "wal", |log| log[(from + ends[n - 1]) / 2] ^= 0x10)
}

/// The content of these files is still in the folder, under any name.
fn kept(dir: &Path, files: &Files, names: &[&str], what: &str) -> Check {
    let there = read_files(dir);
    for name in names {
        if let Some(data) = files.get(*name).filter(|d| !d.is_empty()) {
            if !there.values().any(|d| d == data) {
                return Err(format!("{what}: what was in the file `{name}` before is nowhere in the folder now, only {:?}", there.keys().collect::<Vec<_>>()));
            }
        }
    }
    Ok(())
}

fn repair(t: &T, dir: &Path, expected: usize, what: &str) -> Check {
    let n = t.new_bin(dir).run(&["repair"]).ok(&format!("{what}: `repair`"))?;
    if n != expected as u64 {
        return Err(format!("{what}: `repair` prints `ok {n}`, expected `ok {expected}`"));
    }
    Ok(())
}

fn holds(t: &T, dir: &Path, map: &Map, what: &str) -> Check {
    t.new_bin(dir).run(&["scan"]).prints(&format!("{what}: `scan` after `repair`"), &scan(map))
}

/// Repairs, and looks at everything the brief promises. `n`: the write that must be the last.
fn repairs(t: &T, files: &Files, n: usize, map: &Map, keep: &[&str], what: &str) -> Check {
    let dir = t.store_of(files);
    repair(t, &dir, n, what)?;
    holds(t, &dir, map, what)?;
    kept(&dir, files, keep, what)?;
    works(t, &dir, n as u64, map, what)?;
    kept(&dir, files, keep, what)?;
    t.drop_dir(&dir);
    Ok(())
}

/// The repaired store takes writes, and still has everything afterwards.
fn works(t: &T, dir: &Path, last: u64, map: &Map, what: &str) -> Check {
    let n = t.new_bin(dir).run(&["put", "new", "1"]).ok(&format!("{what}: `put` after `repair`"))?;
    if n <= last {
        return Err(format!("{what}: `put` after `repair` is write {n}, but write {last} was there already"));
    }
    let mut map = map.clone();
    map.insert(b"new".to_vec(), b"1".to_vec());
    holds(t, dir, &map, &format!("{what}, and one `put`"))
}

fn example(t: &T) -> Check {
    let ops: Vec<Op> = (1..=10).map(|i| put(&format!("k{i:02}"), &format!("v{i}"))).collect();
    let files = hit(&read_files(&t.old_store(&lines(&ops))), 7);
    let dir = t.store_of(&files);
    let out = t.new_bin(&dir).run(&["get", "k01"]);
    if out.code != Some(3) {
        return Err(format!("`get` on the damaged store gives {} before `repair`, expected exit code 3", out.show()));
    }
    repair(t, &dir, 6, "ten writes, the seventh damaged")?;
    t.new_bin(&dir).run(&["get", "k06"]).prints("`get k06` after `repair`", b"v6\n")?;
    t.new_bin(&dir).run(&["get", "k07"]).nothing("`get k07` after `repair`")?;
    t.new_bin(&dir).run(&["get", "k10"]).nothing("`get k10` after `repair`")?;
    t.new_bin(&dir).run(&["put", "k07", "again"]).ok("`put k07 again` after `repair`")?;
    t.new_bin(&dir).run(&["get", "k07"]).prints("`get k07` after `repair` and `put`", b"again\n")?;
    let there = read_files(&dir);
    if !there.iter().any(|(name, data)| !["wal", "wal.synced", "snapshot"].contains(&&name[..]) && *data == files["wal"]) {
        return Err(format!("the damaged `wal` is not in the folder under another name; there are {:?}", there.keys().collect::<Vec<_>>()));
    }
    Ok(())
}

/// Every byte of the log, one at a time.
fn log_bytes(t: &T) -> Check {
    let files = store(t, false);
    let ends = ends(&files["wal"]);
    for i in 0..files["wal"].len() {
        let before = ends.iter().filter(|end| **end <= i).count();
        let damaged = with(&files, "wal", |log| log[i] ^= if i % 3 == 0 { 0xff } else { 1 << (i % 8) });
        repairs(t, &damaged, before, &state(&ten()[..before], false), &["wal"], &format!("ten writes, byte {i} of the log changed, which is in write {}", before + 1))?;
    }
    Ok(())
}

/// The log ends too early, at every byte.
fn log_cut(t: &T) -> Check {
    let files = store(t, false);
    let ends = ends(&files["wal"]);
    for i in 0..files["wal"].len() {
        let before = ends.iter().filter(|end| **end <= i).count();
        let damaged = with(&files, "wal", |log| log.truncate(i));
        repairs(t, &damaged, before, &state(&ten()[..before], false), &["wal"], &format!("ten writes, the log cut off after {i} bytes, in write {}", before + 1))?;
    }
    // A disk block that comes back as zeros.
    for n in [1, 7] {
        let from = if n == 1 { 0 } else { ends[n - 2] };
        let damaged = with(&files, "wal", |log| log[from..].fill(0));
        repairs(t, &damaged, n - 1, &state(&ten()[..n - 1], false), &["wal"], &format!("ten writes, the log is all zeros from write {n} on"))?;
    }
    Ok(())
}

/// The writes in a good snapshot are not lost with the log.
fn after_snapshot(t: &T) -> Check {
    let files = store(t, true);
    let ends = ends(&files["wal"]);
    for i in (0..files["wal"].len()).step_by(3) {
        let before = 4 + ends.iter().filter(|end| **end <= i).count();
        for cut in [false, true] {
            let damaged = with(&files, "wal", |log| if cut { log.truncate(i) } else { log[i] ^= 0x41 });
            let what = format!("four writes in the snapshot and six in the log, {} {i} of the log, in write {}", if cut { "cut off at byte" } else { "damage at byte" }, before + 1);
            repairs(t, &damaged, before, &state(&ten()[..before], false), &["wal"], &what)?;
        }
    }
    Ok(())
}

/// Only `wal.synced` is damaged. Every write can still be read, so every write is saved.
fn note(t: &T) -> Check {
    let all = state(&ten(), false);
    for in_snapshot in [false, true] {
        let shape = if in_snapshot { "four writes in the snapshot and six in the log" } else { "ten writes" };
        let mut files = store(t, in_snapshot);
        // The last 24 bytes are the last note. Without older ones, damage in it is never harmless.
        let note = files["wal.synced"].clone();
        files.insert("wal.synced".into(), note[note.len() - 24..].to_vec());
        for i in 0..24 {
            let damaged = with(&files, "wal.synced", |note| note[i] ^= 0x21);
            repairs(t, &damaged, 10, &all, &["wal.synced"], &format!("{shape}, byte {i} of `wal.synced` changed"))?;
        }
        for i in [0, 1, 23] {
            let damaged = with(&files, "wal.synced", |note| note.truncate(i));
            repairs(t, &damaged, 10, &all, &["wal.synced"], &format!("{shape}, `wal.synced` cut off after {i} bytes"))?;
        }
    }
    Ok(())
}

/// When the snapshot is damaged, nobody can say which writes are in the bad bytes. So any
/// part of the snapshot may be saved, or nothing. But the store must work, must not pretend
/// to have the later writes, and must not throw anything away.
fn part_of_snapshot(t: &T, dir: &Path, files: &Files, what: &str) -> Check {
    let n = t.new_bin(dir).run(&["repair"]).ok(&format!("{what}: `repair`"))?;
    if n > 4 {
        return Err(format!("{what}: `repair` prints `ok {n}`, but at least one of the first four writes can't be read"));
    }
    kept(dir, files, &["snapshot", "wal"], what)?;
    let out = t.new_bin(dir).run(&["scan"]);
    let first = scan(&state(&ten()[..4], false));
    let first: Vec<&[u8]> = first.split_inclusive(|b| *b == b'\n').collect();
    if out.code != Some(0) || !out.out.split_inclusive(|b| *b == b'\n').all(|line| first.contains(&line)) {
        return Err(format!("{what}: `scan` after `repair` gives {}, expected at most {}", out.show(), short(&first.concat())));
    }
    let map: Map = out.out.split(|b| *b == b'\n').filter_map(|l| Some((l[..l.iter().position(|b| *b == b'\t')?].to_vec(), l[l.iter().position(|b| *b == b'\t')? + 1..].to_vec()))).collect();
    works(t, dir, n, &map, what)?;
    kept(dir, files, &["snapshot", "wal"], what)
}

fn snapshot(t: &T) -> Check {
    let files = store(t, true);
    let only: Files = [("snapshot".to_string(), files["snapshot"].clone())].into();
    for (damage, bad) in damages(&only, 2) {
        let mut damaged = files.clone();
        damaged.extend(bad);
        let dir = t.store_of(&damaged);
        part_of_snapshot(t, &dir, &damaged, &format!("four writes in the snapshot and six in the log, {damage}"))?;
        t.drop_dir(&dir);
    }
    Ok(())
}

fn missing(t: &T) -> Check {
    let (log, both) = (store(t, false), store(t, true));
    let without = |files: &Files, name: &str| {
        let mut f = files.clone();
        f.remove(name);
        f
    };
    repairs(t, &without(&log, "wal"), 0, &Map::new(), &[], "ten writes, the file `wal` is gone")?;
    repairs(t, &without(&both, "wal"), 4, &state(&ten()[..4], false), &[], "four writes in the snapshot and six in the log, the file `wal` is gone")?;
    repairs(t, &without(&both, "wal.synced"), 10, &state(&ten(), false), &[], "four writes in the snapshot and six in the log, the file `wal.synced` is gone")?;
    repairs(t, &without(&hit(&log, 7), "wal.synced"), 6, &state(&ten()[..6], false), &["wal"], "ten writes, the seventh damaged, and the file `wal.synced` is gone")?;
    let files = without(&both, "snapshot");
    let dir = t.store_of(&files);
    part_of_snapshot(t, &dir, &files, "four writes in the snapshot and six in the log, the file `snapshot` is gone")
}

fn two_places(t: &T) -> Check {
    let (log, both) = (store(t, false), store(t, true));
    let bad_note = |files: &Files| {
        with(files, "wal.synced", |note| note.iter_mut().for_each(|b| *b ^= 0x5a))
    };
    let after = |n: usize| state(&ten()[..n], false);
    repairs(t, &hit(&hit(&log, 4), 8), 3, &after(3), &["wal"], "ten writes, the fourth and the eighth damaged")?;
    repairs(t, &hit(&hit(&log, 9), 10), 8, &after(8), &["wal"], "ten writes, the last two damaged")?;
    repairs(t, &bad_note(&hit(&log, 7)), 6, &after(6), &["wal", "wal.synced"], "ten writes, the seventh and `wal.synced` damaged")?;
    repairs(t, &bad_note(&hit(&both, 3)), 6, &after(6), &["wal", "wal.synced"], "four writes in the snapshot and six in the log, the seventh and `wal.synced` damaged")?;
    let files = with(&hit(&both, 3), "snapshot", |s| s[20] ^= 1);
    let dir = t.store_of(&files);
    part_of_snapshot(t, &dir, &files, "four writes in the snapshot and six in the log, the snapshot and the seventh damaged")
}

/// The pieces are whole, but the log as a whole is not what was written.
fn odd_log(t: &T) -> Check {
    let files = store(t, false);
    let ends = ends(&files["wal"]);
    let log = files["wal"].clone();
    let write = |n: usize| log[if n == 1 { 0 } else { ends[n - 2] }..ends[n - 1]].to_vec();
    let build = |parts: Vec<Vec<u8>>| with(&files, "wal", |log| *log = parts.concat());
    let bad_kind = {
        let mut w = write(7)[8..].to_vec();
        w[12] = 77;
        frame(&w)
    };
    let row = |r: std::ops::RangeInclusive<usize>| r.map(write).collect::<Vec<_>>();
    let cases = [
        ("the seventh is missing in the log", build([row(1..=6), row(8..=10)].concat()), 6),
        ("the first is missing in the log", build(row(2..=10)), 0),
        ("the seventh is twice in the log", build([row(1..=7), row(7..=10)].concat()), 7),
        ("the seventh and the eighth have changed places", build([row(1..=6), row(8..=8), row(7..=7), row(9..=10)].concat()), 6),
        ("the seventh is of a kind that doesn't exist", build([row(1..=6), vec![bad_kind], row(8..=10)].concat()), 6),
        ("some other bytes are between the sixth and the seventh", build([row(1..=6), vec![b"garbage".to_vec()], row(7..=10)].concat()), 6),
    ];
    for (what, files, n) in cases {
        repairs(t, &files, n, &state(&ten()[..n], false), &["wal"], &format!("ten writes, {what}"))?;
    }
    Ok(())
}

/// A crash in `compact` leaves the new snapshot and the old log. Then the old log gets damaged:
/// nothing is lost, because the snapshot has it all.
fn in_compact(t: &T) -> Check {
    for in_snapshot in [false, true] {
        let mut files = store(t, in_snapshot);
        let dir = t.store_of(&files);
        t.old_bin(&dir).run(&["compact"]).ok("`compact` of the old program")?;
        files.insert("snapshot".into(), read_files(&dir)["snapshot"].clone());
        for n in [1, 3, 6] {
            repairs(t, &hit(&files, n), 10, &state(&ten(), false), &["wal"], &format!("a crash late in `compact`, and then write {n} of the old log damaged"))?;
        }
    }
    Ok(())
}

/// Nothing changes: the files are the same, and no file with anything in it is new.
fn unchanged(t: &T, dir: &Path, what: &str, last: u64, map: &Map) -> Check {
    let before = read_files(dir);
    for _ in 0..2 {
        let n = t.new_bin(dir).run(&["repair"]).ok(&format!("`repair` on {what}"))?;
        if n != last {
            return Err(format!("`repair` on {what} prints `ok {n}`, expected `ok {last}`"));
        }
        let mut after = read_files(dir);
        after.retain(|name, data| before.contains_key(name) || !data.is_empty());
        if after != before {
            let names: Vec<_> = after.keys().chain(before.keys()).filter(|n| after.get(*n) != before.get(*n)).collect();
            return Err(format!("`repair` on {what}, which is fine, changes {names:?}"));
        }
    }
    t.new_bin(dir).run(&["scan"]).prints(&format!("`scan` after `repair` on {what}"), &scan(map))
}

fn healthy(t: &T) -> Check {
    for (what, files, map, last) in old_shapes(t).into_iter().take(5) {
        unchanged(t, &t.store_of(&files), what, last, &map)?;
    }
    // Made by the new program itself.
    let dir = t.store();
    for ops in [&ten()[..3], &[Op::Compact], &ten()[3..]] {
        t.new_bin(&dir).stdin(&lines(ops)).run(&["load"]).ok("").ok();
        let done = if ops.len() == 7 { 10 } else { 3 };
        unchanged(t, &dir, "a store of the new program", done, &state(&ten()[..done as usize], false))?;
    }
    // Nothing was ever written. Any command makes the files of an empty store today.
    let dir = t.store();
    std::fs::create_dir_all(&dir).unwrap();
    for _ in 0..2 {
        let n = t.new_bin(&dir).run(&["repair"]).ok("`repair` in an empty folder")?;
        if n != 0 {
            return Err(format!("`repair` in an empty folder prints `ok {n}`"));
        }
    }
    works(t, &dir, 0, &Map::new(), "an empty folder")
}

/// What a crash leaves is no damage: every command works on it today, and nothing gets lost.
fn leftovers(t: &T) -> Check {
    for (what, files, map, last) in old_shapes(t).into_iter().skip(5) {
        let dir = t.store_of(&files);
        repair(t, &dir, last as usize, what)?;
        holds(t, &dir, &map, what)?;
        works(t, &dir, last, &map, what)?;
    }
    Ok(())
}

fn twice(t: &T) -> Check {
    for in_snapshot in [false, true] {
        let files = store(t, in_snapshot);
        let damaged = hit(&files, if in_snapshot { 3 } else { 7 });
        let dir = t.store_of(&damaged);
        repair(t, &dir, 6, "the seventh of ten writes damaged")?;
        let names = |dir: &Path| read_files(dir).into_iter().filter(|(_, d)| !d.is_empty()).map(|(n, _)| n).collect::<Vec<_>>();
        let first = names(&dir);
        for _ in 0..2 {
            repair(t, &dir, 6, "a store that was just repaired")?;
            holds(t, &dir, &state(&ten()[..6], false), "a second `repair`")?;
        }
        if names(&dir) != first {
            return Err(format!("a second `repair` finds nothing to do but makes the files {first:?} into {:?}", names(&dir)));
        }
        kept(&dir, &damaged, &["wal"], "`repair` twice")?;
    }
    Ok(())
}

/// Damage and repair again and again: every damaged file stays.
fn again(t: &T) -> Check {
    let dir = t.store_of(&hit(&store(t, false), 7));
    let mut all = vec![read_files(&dir)];
    repair(t, &dir, 6, "the seventh of ten writes damaged")?;
    for round in 1..=11 {
        t.new_bin(&dir).stdin(format!("put r{round} 1\nput s{round} 2\nput t{round} 3\n").as_bytes()).run(&["load"]).no_crash("`load`")?;
        let mut files = read_files(&dir);
        let Some(log) = files.get_mut("wal").filter(|log| log.len() > 20) else { return Ok(()) };
        let at = log.len() - 5;
        log[at] ^= 0x40;
        std::fs::write(dir.join("wal"), &log).unwrap();
        if t.new_bin(&dir).run(&["scan"]).code != Some(3) {
            return Err(format!("round {}: a changed byte in the last write of the log is not noticed", round + 1));
        }
        all.push([("wal".to_string(), files["wal"].clone())].into());
        t.new_bin(&dir).run(&["repair"]).ok(&format!("`repair` number {}", round + 1))?;
        for (i, files) in all.iter().enumerate() {
            kept(&dir, files, &["wal"], &format!("after `repair` number {}, the damaged log from before `repair` number {}", round + 1, i + 1))?;
        }
        let out = t.new_bin(&dir).run(&["get", &format!("s{round}")]);
        out.prints(&format!("after `repair` number {}: `get` of a write before the damage", round + 1), b"2\n")?;
        t.new_bin(&dir).run(&["get", &format!("t{round}")]).nothing(&format!("after `repair` number {}: `get` of the damaged write", round + 1))?;
    }
    Ok(())
}

fn then_use(t: &T) -> Check {
    for (in_snapshot, damaged) in [(false, 7), (true, 3), (false, 1)] {
        let files = hit(&store(t, in_snapshot), damaged);
        let n = if damaged == 1 { 0 } else { 6 };
        let dir = t.store_of(&files);
        let mut ops = ten()[..n].to_vec();
        repair(t, &dir, n, "one of ten writes damaged")?;
        let mut last = n as u64;
        for more in [&[put("x", "1"), del("a")][..], &[Op::Compact], &[put("a", "7"), put("y", "2 3"), Op::Compact, del("x")], &[Op::Compact, Op::Compact], &[del("never"), put("a", "9")]] {
            let out = t.new_bin(&dir).stdin(&lines(more)).run(&["load"]);
            if out.code != Some(0) || out.acks() != more.len() {
                return Err(format!("`load` on a repaired store gives {}", out.show()));
            }
            ops.extend_from_slice(more);
            holds(t, &dir, &state(&ops, false), "after more use")?;
            let now = t.new_bin(&dir).run(&["repair"]).ok("`repair` on a store that was repaired and used")?;
            let writes = more.iter().filter(|op| **op != Op::Compact).count() as u64;
            if now < last + writes {
                return Err(format!("`repair` on a store that was repaired and used prints `ok {now}`, but there were {} writes", last + writes));
            }
            last = now;
        }
        kept(&dir, &files, &["wal"], "after more use")?;
    }
    Ok(())
}

/// The same on a store that the new program wrote, as long as its log grows with each write.
fn new_store(t: &T) -> Check {
    for first in [0, 4] {
        let dir = t.store();
        let mut sizes = vec![];
        for (i, op) in ten().iter().enumerate() {
            t.new_bin(&dir).stdin(&lines(std::slice::from_ref(op))).run(&["load"]).ok("`load`")?;
            if i + 1 == first {
                t.new_bin(&dir).run(&["compact"]).ok("`compact`")?;
                sizes = vec![0; i];
            }
            sizes.push(std::fs::metadata(dir.join("wal")).map(|m| m.len()).unwrap_or(0) as usize);
        }
        if !sizes[first.max(1) - 1..].windows(2).all(|w| w[0] < w[1]) {
            return Ok(());
        }
        let files = read_files(&dir);
        for n in first..10 {
            let from = if n == 0 { 0 } else { sizes[n - 1] };
            for at in [from, (from + sizes[n]) / 2, sizes[n] - 1] {
                let damaged = with(&files, "wal", |log| log[at] ^= 0x10);
                repairs(t, &damaged, n, &state(&ten()[..n], false), &["wal"], &format!("ten writes by the new program, write {} damaged", n + 1))?;
            }
        }
    }
    Ok(())
}

/// The damaged stores for crashes and failing disks, with the last write that can be saved.
/// `None` is a damaged snapshot.
fn some_damaged(t: &T) -> Vec<(&'static str, Files, Option<usize>)> {
    let (log, both) = (store(t, false), store(t, true));
    vec![
        ("the seventh of ten writes damaged", hit(&log, 7), Some(6)),
        ("the first of ten writes damaged", hit(&log, 1), Some(0)),
        ("four writes in the snapshot and six in the log, the seventh damaged", hit(&both, 3), Some(6)),
        ("four writes in the snapshot and six in the log, `wal.synced` damaged", with(&both, "wal.synced", |n| n.iter_mut().for_each(|b| *b ^= 0x5a)), Some(10)),
        ("four writes in the snapshot and six in the log, the snapshot damaged", with(&both, "snapshot", |s| s[20] ^= 1), None),
    ]
}

/// A second `repair` after one that did not get to its end.
fn once_more(t: &T, dir: &Path, damaged: &Files, n: Option<usize>, what: &str) -> Check {
    // Is there a wrong answer in between?
    if let Some(n) = n {
        let copy = t.store_of(&read_files(dir));
        let out = t.new_bin(&copy).run(&["scan"]);
        honest(&out, &scan(&state(&ten()[..n], false)), &format!("{what}: `scan` before the next `repair`"))?;
        t.drop_dir(&copy);
    }
    kept(dir, damaged, &["wal", "snapshot"], what)?;
    match n {
        Some(n) => {
            repair(t, dir, n, &format!("{what}, and `repair` again"))?;
            holds(t, dir, &state(&ten()[..n], false), what)?;
        }
        None => part_of_snapshot(t, dir, damaged, &format!("{what}, and `repair` again"))?,
    }
    kept(dir, damaged, &["wal"], what)
}

fn crash(t: &T) -> Check {
    for (what, damaged, n) in some_damaged(t) {
        // The content that must stay. Without damage in the log or a loss of writes it may go on in new files.
        let mut stay = damaged.clone();
        if n == Some(10) {
            stay.remove("wal");
        }
        if n.is_some() {
            stay.remove("snapshot");
        }
        for crash in crash_states(t, &damaged, &["repair"], b"", None)? {
            let dir = t.store_of(&crash.files);
            let when = format!("{what}, a crash in `repair` ({})", crash.when);
            if let (Some(n), true) = (n, crash.acks() > 0) {
                t.new_bin(&dir).run(&["scan"]).prints(&format!("{when} after it said ok: `scan`"), &scan(&state(&ten()[..n], false)))?;
            }
            once_more(t, &dir, &stay, n, &when)?;
            t.drop_dir(&dir);
        }
    }
    Ok(())
}

fn diskfail(t: &T) -> Check {
    for (what, damaged, n) in some_damaged(t) {
        let mut stay = damaged.clone();
        if n == Some(10) {
            stay.remove("wal");
        }
        if n.is_some() {
            stay.remove("snapshot");
        }
        for (how, words) in [("eio", "fails"), ("full", "finds the disk full")] {
            for call in 1..400 {
                let dir = t.store_of(&damaged);
                let trace = t.path("trace");
                let out = t.new_bin(&dir).trace(&trace).fail(format!("{call}:{how}")).run(&["repair"]);
                let when = format!("{what}, disk call {call} of `repair` {words}");
                out.no_crash(&when)?;
                let was_hit = failed(&trace);
                let _ = std::fs::remove_file(&trace);
                if out.code == Some(0) {
                    if let Some(n) = n {
                        t.new_bin(&dir).run(&["scan"]).prints(&format!("{when}, and it still says ok: `scan`"), &scan(&state(&ten()[..n], false)))?;
                    }
                } else if out.acks() > 0 {
                    return Err(format!("{when}: it gives {}, so it says ok and fails", out.show()));
                }
                once_more(t, &dir, &stay, n, &when)?;
                t.drop_dir(&dir);
                if !was_hit {
                    break;
                }
            }
        }
    }
    Ok(())
}

/// The disk can't read a file at all, now. Whatever `repair` makes of it, the file must stay.
fn unreadable(t: &T) -> Check {
    for files in [store(t, false), store(t, true), hit(&store(t, true), 3)] {
        for name in ["wal", "wal.synced", "snapshot"] {
            if !files.contains_key(name) {
                continue;
            }
            let dir = t.store_of(&files);
            let out = t.new_bin(&dir).env("MK_DIR", dir.to_str().unwrap()).env("MK_NOREAD", name).run(&["repair"]);
            let what = format!("`repair` when the disk can't read `{name}`");
            out.no_crash(&what)?;
            let keep: &[&str] = if name == "wal.synced" { &[name] } else { &[name, "wal"] };
            // Writes that were all saved elsewhere need no old file.
            if out.code != Some(0) || name != "wal.synced" {
                kept(&dir, &files, keep, &format!("{what}, which gives {}", out.show()))?;
            }
        }
    }
    Ok(())
}

fn lock(t: &T) -> Check {
    beside_load(t, &["repair"], |_, _| Ok(()))?;
    let damaged = hit(&store(t, true), 3);
    for _ in 0..10 {
        let dir = t.store_of(&damaged);
        let mut all: Vec<_> = (0..4)
            .map(|_| Command::new(&t.env.new).arg(&dir).arg("repair").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap())
            .collect();
        let start = Instant::now();
        for child in &mut all {
            while child.try_wait().unwrap().is_none() {
                if start.elapsed() > STUCK {
                    let _ = child.kill();
                    return Err("four `repair` at the same time never end".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        let what = "four `repair` at the same time";
        kept(&dir, &damaged, &["wal"], what)?;
        repair(t, &dir, 6, &format!("{what}, then one more"))?;
        holds(t, &dir, &state(&ten()[..6], false), what)?;
        kept(&dir, &damaged, &["wal"], what)?;
    }
    Ok(())
}

/// Long and strange keys and values come through a repair as they were.
fn large(t: &T) -> Check {
    let k = vec![b'\xff'; 1024];
    let big = |b: u8, key: usize| vec![b; max_value(key)];
    let ops = [
        Op::Put(b"\xff\xfe\t".to_vec(), b"\x00\x80 \r".to_vec()),
        Op::Put(k.clone(), big(b'x', 1024)),
        Op::Put(b"m".to_vec(), big(b'\x00', 1)),
        Op::Put(b"e".to_vec(), vec![]),
        Op::Put(k, big(b'y', 1024)),
        Op::Put(b"lost".to_vec(), big(b'z', 4)),
        Op::Put(b"lost2".to_vec(), b"1".to_vec()),
    ];
    let log = read_files(&t.old_store(&lines(&ops)));
    let both = read_files(&t.old_store(&lines(&[&ops[..3], &[Op::Compact], &ops[3..]].concat())));
    for (files, n) in [(log, 6), (both, 3)] {
        repairs(t, &hit(&files, n), 5, &state(&ops[..5], false), &["wal"], "values of a megabyte, the sixth of seven writes damaged")?;
    }
    Ok(())
}

fn big(t: &T) -> Check {
    for (kept, logged, bad) in [(0, 100_000, 90_001), (100_000, 60_000, 160_000)] {
        let files = big_store(kept, logged, pair);
        let files = hit(&files, bad - kept as usize);
        let map: Map = (1..bad as u64).map(pair).collect();
        repairs(t, &files, bad - 1, &map, &["wal"], &format!("{} writes, number {bad} damaged", kept + logged))?;
    }
    Ok(())
}
