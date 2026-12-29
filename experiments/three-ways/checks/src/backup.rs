//! The case `backup`.
//!
//! Each check gets a folder with two folders in it: `src`, the store, and `out`, where the copy goes. In `out`
//! there are already things of the user, which must stay. The stores are made by the old program.

use crate::crash::*;
use crate::harness::*;
use crate::model::*;
use crate::shared::{damages, max_value, old_shapes, pair, same, RunningNode};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{symlink, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

pub const ALL: &[(&str, fn(&T) -> Check)] = &[
    ("backup-example", example),
    ("backup-contents", contents),
    ("backup-every-command", every_command),
    ("backup-ttl", keys_that_end),
    ("backup-ttl-over", keys_that_are_over),
    ("backup-numbers", numbers),
    ("backup-own-store", own_store),
    ("backup-random", random),
    ("backup-bytes", bytes),
    ("backup-empty", empty),
    ("backup-no-source", no_source),
    ("backup-big", big),
    ("backup-paths", paths),
    ("backup-other-disk", other_disk),
    ("backup-usage", usage),
    ("backup-full-stdout", full_stdout),
    ("backup-no-parent", no_parent),
    ("backup-over-file", over_file),
    ("backup-over-empty-folder", over_empty_folder),
    ("backup-over-folder", over_folder),
    ("backup-over-store", over_store),
    ("backup-over-itself", over_itself),
    ("backup-over-link", over_link),
    ("backup-over-neighbour", over_neighbour),
    ("backup-inside-source", inside_source),
    ("backup-no-rights", no_rights),
    ("backup-damaged", damaged),
    ("backup-unreadable", unreadable),
    ("backup-beside-load", beside_load),
    ("backup-beside-put", beside_put),
    ("backup-target-in-use", target_in_use),
    ("backup-two-at-once", two_at_once),
    ("backup-node", node),
    ("backup-crash", crash),
    ("backup-crash-target", crash_target),
    ("backup-diskfail", diskfail),
    ("backup-again", again),
];

/// The folder with `src` and `out`.
struct World<'a> {
    t: &'a T<'a>,
    root: PathBuf,
    /// What `src` holds, and the number of its last write.
    map: Map,
    last: u64,
}

fn world<'a>(t: &'a T, files: &Files, map: &Map, last: u64) -> World<'a> {
    let root = t.path("world");
    write_files(&root.join("src"), files);
    let mine = [("photo.jpg", "mine"), ("last week/wal", "mine too"), ("last week/notes", "")];
    write_files(&root.join("out"), &mine.map(|(n, d)| (n.to_string(), d.into())).into());
    World { t, root, map: map.clone(), last }
}

/// A store with pairs in the snapshot and in the log, and with everything that can be in a log.
fn usual() -> Vec<Op> {
    vec![
        put("a", "1"), put("b", "2"), put("gone", "x"), put("a", "3"), Op::Compact, del("gone"), put("c", "4 four"), put("b", "5"),
        ttl("e", "ends", 100_000_000), put("d", ""), del("c"),
    ]
}
const USUAL_LAST: u64 = 10;

fn usual_world<'a>(t: &'a T) -> World<'a> {
    let ops = usual();
    world(t, &read_files(&t.old_store(&lines(&ops))), &state(&ops, false), USUAL_LAST)
}

impl World<'_> {
    fn src(&self) -> PathBuf {
        self.root.join("src")
    }
    fn at(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
    fn cmd(&self) -> Cmd<'_> {
        self.t.new_bin(&self.src()).within(&self.root)
    }
    fn done(&self) {
        self.t.drop_dir(&self.root);
    }
    /// The same store and the same neighbours, in a new folder that looks like this.
    fn with(&self, tree: &Tree) -> World<'_> {
        let root = self.t.path("world");
        write_tree(&root, tree);
        World { t: self.t, root, map: self.map.clone(), last: self.last }
    }
}

fn run_to(cmd: Cmd, target: &Path) -> Out {
    cmd.run_bytes(&[b"backup", target.as_os_str().as_bytes()])
}

/// `dir` is a store that holds exactly this, and every command says so. It gets one more write.
fn is_whole(t: &T, dir: &Path, map: &Map, last: u64, what: &str) -> Check {
    t.new_bin(dir).run(&["scan"]).prints(&format!("{what}: `scan`"), &scan(map))?;
    t.new_bin(dir).run(&["count"]).prints(&format!("{what}: `count`"), format!("{}\n", map.len()).as_bytes())?;
    t.new_bin(dir).run(&["put", "~", "new"]).prints(&format!("{what}: the next `put`"), format!("ok {}\n", last + 1).as_bytes())?;
    let mut map = map.clone();
    map.insert(b"~".to_vec(), b"new".to_vec());
    t.new_bin(dir).run(&["compact"]).prints(&format!("{what}: `compact`"), format!("ok {}\n", last + 1).as_bytes())?;
    t.new_bin(dir).run(&["scan"]).prints(&format!("{what}: `scan` after a `put`"), &scan(&map))
}

/// A folder of its own with the same files, so that looking at a store doesn't change it.
fn twin(t: &T, dir: &Path) -> PathBuf {
    let twin = t.path("twin");
    write_tree(&twin, &read_tree(dir));
    twin
}

fn twin_is_whole(t: &T, dir: &Path, map: &Map, last: u64, what: &str) -> Check {
    let twin = twin(t, dir);
    is_whole(t, &twin, map, last, what)?;
    t.drop_dir(&twin);
    Ok(())
}

/// There is nothing under this name, or a folder without a single byte in it. All commands take both for
/// the same today, so nobody can take it for a copy.
fn is_nothing(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_err() || dir.is_dir() && read_tree(dir).values().all(|n| *n == Node::Folder || *n == Node::File(vec![]))
}

/// After something went wrong, nobody may take a half copy for a good one: there is nothing, or every command
/// refuses it, or it is whole.
fn no_half_copy(t: &T, dir: &Path, map: &Map, last: u64, what: &str) -> Check {
    if is_nothing(dir) {
        return Ok(());
    }
    let looked_at = if dir.is_dir() { twin(t, dir) } else { dir.to_path_buf() };
    let out = t.new_bin(&looked_at).run(&["scan"]);
    out.no_crash(&format!("{what}: `scan` on the copy"))?;
    if out.code == Some(0) {
        if out.out != scan(map) {
            return Err(format!("{what}: `scan` answers on a half copy as if all were well: it gives {}, expected {} or an error; there are {:?}", out.show(), short(&scan(map)), read_tree(dir).keys().collect::<Vec<_>>()));
        }
        is_whole(t, &looked_at, map, last, &format!("{what}: the copy"))?;
    } else {
        let other = t.path("other");
        let other = other.to_str().unwrap();
        for args in [&["scan"][..], &["get", "a"], &["count"], &["put", "x", "y"], &["del", "a"], &["compact"], &["load"], &["backup", other]] {
            let out = t.new_bin(&looked_at).stdin(b"put x y\n").run(args);
            out.no_crash(&format!("{what}: `{}` on the copy", args[0]))?;
            if out.code == Some(0) || out.err.is_empty() {
                return Err(format!("{what}: the copy is not whole, and `scan` refuses it, but `{}` gives {}", args[0], out.show()));
            }
        }
        if !is_nothing(Path::new(other)) {
            return Err(format!("{what}: `backup` of a half copy fails and leaves a folder with something in it"));
        }
    }
    if looked_at != dir {
        t.drop_dir(&looked_at);
    }
    Ok(())
}

/// Everything that was there is there, and as it was. `src` is looked at in other ways.
fn all_there(before: &Tree, after: &Tree, what: &str) -> Check {
    for (name, node) in before.iter().filter(|(name, _)| *name != "src" && !name.starts_with("src/")) {
        if after.get(name) != Some(node) {
            return Err(format!("{what}: `{name}` was there before, and now it is {}", match after.get(name) {
                None => "gone".into(),
                Some(Node::File(data)) => format!("a file with {}", short(data)),
                Some(other) => format!("{other:?}"),
            }));
        }
    }
    Ok(())
}

/// Backs up, and looks at everything that must be so whatever happens. `true` if it says that there is a copy.
fn attempt(w: &World, target: &Path, how: impl FnOnce(Cmd) -> Cmd, what: &str) -> Result<bool, String> {
    let before = read_tree(&w.root);
    let fresh = is_nothing(target) && std::fs::symlink_metadata(target).map_or(true, |m| !m.is_symlink());
    let inside = |tree: &Tree| target.strip_prefix(&w.root).map(|t| part(tree, t.to_str().unwrap())).unwrap_or_default();
    let out = run_to(how(w.cmd()), target);
    let after = read_tree(&w.root);
    out.no_crash(what)?;
    all_there(&before, &after, &format!("{what}, which gives {}", out.show()))?;
    twin_is_whole(w.t, &w.src(), &w.map, w.last, &format!("{what}, then the first store"))?;
    if out.code == Some(0) {
        let n = out.ok(what)?;
        if n != w.last {
            return Err(format!("{what} prints `ok {n}`, expected `ok {}`", w.last));
        }
        twin_is_whole(w.t, target, &w.map, w.last, &format!("{what}, then the copy"))?;
        return Ok(true);
    }
    refusal(&out, what)?;
    if fresh {
        no_half_copy(w.t, target, &w.map, w.last, what)?;
    } else if inside(&before) != inside(&after) {
        return Err(format!("{what} is refused, but there are new things in the folder: {:?}", inside(&after).keys().collect::<Vec<_>>()));
    }
    Ok(false)
}

fn refusal(out: &Out, what: &str) -> Check {
    if out.acks() > 0 {
        return Err(format!("{what} gives {}, so it says ok and fails", out.show()));
    }
    if out.err.trim().is_empty() {
        return Err(format!("{what} gives {}, without a word about why", out.show()));
    }
    Ok(())
}

/// The same where nothing stands in the way.
fn copies(w: &World, target: &Path, what: &str) -> Check {
    if !attempt(w, target, |c| c, what)? {
        let out = run_to(w.cmd(), target);
        return Err(format!("{what} gives {}, expected `ok {}`", out.show(), w.last));
    }
    Ok(())
}

fn refused(w: &World, target: &Path, what: &str) -> Check {
    if attempt(w, target, |c| c, what)? {
        return Err(format!("{what} says that there is a copy, but there can't be one"));
    }
    Ok(())
}

fn example(t: &T) -> Check {
    let ops: Vec<Op> = (1..=10).map(|i| put(&format!("k{i}"), &format!("v{i}"))).collect();
    let mydir = t.old_store(&lines(&ops));
    let usb = t.path("usb");
    std::fs::create_dir(&usb).unwrap();
    let monday = usb.join("monday");
    let out = run_to(t.new_bin(&mydir), &monday);
    if out.ok("ten writes, then `backup`")? != 10 {
        return Err(format!("ten writes, then `backup` gives {}, expected `ok 10`", out.show()));
    }
    for dir in [&monday, &mydir] {
        t.new_bin(dir).run(&["get", "k3"]).prints("`get k3`", b"v3\n")?;
        is_whole(t, dir, &state(&ops, false), 10, "ten writes, then `backup`")?;
    }
    Ok(())
}

/// Every shape a store can have today, also after a crash.
/// A write that a crash cut off can't be told from damage at the end of the log. The user of one build was asked,
/// and wanted a refusal that says to run `repair` first. So both are right: a whole copy, or this refusal and nothing made.
/// Added after the builds were done, see README.md.
fn repaired_if_asked<'a>(w: World<'a>, what: &str, files: &Files) -> Result<World<'a>, String> {
    if what != "a store with a write that a crash cut off" {
        return Ok(w);
    }
    let out = run_to(w.cmd(), &w.at("out/try"));
    if out.code != Some(3) || !out.err.contains("repair") {
        // Not refused, so the copy has to be whole. A new world, because this run may have mended the store.
        w.done();
        return Ok(world(w.t, files, &w.map, w.last));
    }
    if !out.out.is_empty() || w.at("out/try").exists() || read_files(&w.src()) != *files {
        return Err(format!("`backup` of {what} is refused, but it left something behind or printed something"));
    }
    w.t.new_bin(&w.src()).run(&["repair"]).prints("`repair` after the refusal", format!("ok {}\n", w.last).as_bytes())?;
    Ok(w)
}

fn contents(t: &T) -> Check {
    for (what, files, map, last) in old_shapes(t) {
        let w = world(t, &files, &map, last);
        let w = repaired_if_asked(w, what, &files)?;
        copies(&w, &w.at("out/copy"), &format!("`backup` of {what}"))?;
        w.done();
    }
    Ok(())
}

/// The copy answers every command as the old program does on the first store.
fn every_command(t: &T) -> Check {
    for (what, files, map, last) in old_shapes(t) {
        let w = world(t, &files, &map, last);
        let w = repaired_if_asked(w, what, &files)?;
        let copy = w.at("out/copy");
        run_to(w.cmd(), &copy).ok(&format!("`backup` of {what}"))?;
        let old = t.store_of(&files);
        // What a crash left is put in order by the first command. The copy has none of it.
        t.old_bin(&old).run(&["scan"]);
        let run: &[(&[&str], &[u8])] = &[
            (&["repair"], b""), (&["scan"], b""), (&["get", "a"], b""), (&["get", "nope"], b""), (&["count"], b""), (&["count", "a"], b""),
            (&["put", "x", "1"], b""), (&["put", "y", "2", "ttl", "1000000"], b""), (&["del", "a"], b""), (&["del", "nope"], b""),
            (&["load"], b"put l 1\ncompact\nput m two words\ndel x\n"), (&["repair"], b""), (&["scan"], b""), (&["compact"], b""), (&["count"], b""),
            (&["put", "", "x"], b""), (&["put", "z", ""], b""), (&["scan"], b""), (&["repair"], b""),
        ];
        for (args, stdin) in run {
            let args: Vec<&[u8]> = args.iter().map(|a| a.as_bytes()).collect();
            same(t, &copy, &old, &args, Some(stdin)).map_err(|e| format!("on the copy of {what}: {e}"))?;
        }
        // A copy can be copied too.
        let n = run_to(t.new_bin(&copy), &w.at("out/copy of the copy")).ok("`backup` of a copy")?;
        let right = t.old_bin(&old).run(&["scan"]).out;
        t.new_bin(&w.at("out/copy of the copy")).run(&["scan"]).prints("`scan` on a copy of a copy", &right)?;
        t.old_bin(&old).run(&["compact"]).prints("the number of a copy of a copy", format!("ok {n}\n").as_bytes())?;
        w.done();
    }
    Ok(())
}

fn keys_that_end(t: &T) -> Check {
    for compact in [&b""[..], b"compact\n"] {
        let clock = Clock::new(t);
        let w = world(t, &Files::new(), &Map::new(), 0);
        let copy = w.at("out/copy");
        let start = [b"put a 1\nput b 2 ttl 100\nput c 3 ttl 1000\n", compact, b"put d 4 ttl 1000\nput a 5 ttl 1000\n"].concat();
        t.old_bin(&w.src()).clock(&clock).stdin(&start).run(&["load"]).no_crash("load")?;
        clock.at(50);
        run_to(w.cmd().clock(&clock), &copy).ok("`backup` with keys that end")?;
        let what = "keys with 100 and 1000 seconds, `backup` after 50";
        for (second, right) in [(50, &b"a\t5\nb\t2\nc\t3\nd\t4\n"[..]), (80, b"a\t5\nb\t2\nc\t3\nd\t4\n"), (110, b"a\t5\nc\t3\nd\t4\n"), (980, b"a\t5\nc\t3\nd\t4\n"), (1010, b"")] {
            clock.at(second);
            for (which, dir) in [("the first store", w.src()), ("the copy", copy.clone())] {
                t.new_bin(&dir).clock(&clock).run(&["scan"]).prints(&format!("{what}: `scan` on {which} after {second} seconds"), right)?;
                if second == 110 {
                    t.new_bin(&dir).clock(&clock).run(&["compact"]).prints(&format!("{what}: `compact` on {which}"), b"ok 5\n")?;
                }
            }
        }
        w.done();
    }
    Ok(())
}

/// Keys whose time was over before the copy was made.
fn keys_that_are_over(t: &T) -> Check {
    for compact in [&b""[..], b"compact\n"] {
        let clock = Clock::new(t);
        let w = world(t, &Files::new(), &Map::new(), 0);
        let copy = w.at("out/copy");
        let start = [b"put a old\nput b 1\nput c 1 ttl 10\n", compact, b"put a new ttl 10\nput d 1 ttl 10\n"].concat();
        t.old_bin(&w.src()).clock(&clock).stdin(&start).run(&["load"]).no_crash("load")?;
        clock.at(30);
        let n = run_to(w.cmd().clock(&clock), &copy).ok("`backup` with keys that are over")?;
        let what = "five writes, three of keys that are over now, then `backup`";
        if n != 5 {
            return Err(format!("{what} prints `ok {n}`, expected `ok 5`"));
        }
        for dir in [w.src(), copy] {
            let run = |args: &[&str]| t.new_bin(&dir).clock(&clock).run(args);
            run(&["get", "a"]).nothing(&format!("{what}: `get` of a key that is over"))?;
            run(&["scan"]).prints(&format!("{what}: `scan`"), b"b\t1\n")?;
            run(&["count"]).prints(&format!("{what}: `count`"), b"1\n")?;
            run(&["put", "c", "again"]).prints(&format!("{what}: `put`"), b"ok 6\n")?;
            run(&["compact"]).prints(&format!("{what}: `compact`"), b"ok 6\n")?;
            run(&["scan"]).prints(&format!("{what}: `scan`"), b"b\t1\nc\tagain\n")?;
        }
        w.done();
    }
    Ok(())
}

/// Both go on from the same number, each on its own.
fn numbers(t: &T) -> Check {
    let w = usual_world(t);
    let (src, copy) = (w.src(), w.at("out/copy"));
    let ok = |dir: &Path, args: &[&str], n: u64, what: &str| t.new_bin(dir).run(args).prints(what, format!("ok {n}\n").as_bytes());
    copies(&w, &copy, "`backup`")?;
    let n = w.last;
    ok(&copy, &["compact"], n, "`compact` on the copy")?;
    ok(&src, &["put", "s", "1"], n + 1, "the first `put` on the first store after `backup`")?;
    ok(&src, &["put", "s", "2"], n + 2, "the second `put` on the first store after `backup`")?;
    ok(&copy, &["put", "c", "1"], n + 1, "the first `put` on the copy")?;
    ok(&copy, &["del", "a"], n + 2, "the second write on the copy")?;
    ok(&copy, &["del", "c"], n + 3, "the third write on the copy")?;
    ok(&src, &["compact"], n + 2, "`compact` on the first store after `backup`")?;
    for (from, to, n) in [(&src, "out/second", n + 2), (&copy, "out/third", n + 3)] {
        let got = run_to(t.new_bin(from), &w.at(to)).ok("a second `backup`")?;
        if got != n {
            return Err(format!("a `backup` after more writes prints `ok {got}`, expected `ok {n}`"));
        }
        ok(&w.at(to), &["put", "x", "1"], n + 1, "`put` on a second copy")?;
    }
    Ok(())
}

/// Nothing that happens to one of them shows in the other, not even that it is gone or somewhere else.
fn own_store(t: &T) -> Check {
    let w = usual_world(t);
    let (src, copy) = (w.src(), w.at("out/copy"));
    let run = |dir: &Path, args: &[&str]| t.new_bin(dir).run(args).ok(&format!("`{}` after `backup`", args[0])).map(drop);
    let holds = |dir: &Path, map: &Map, what: &str| t.new_bin(dir).run(&["scan"]).prints(what, &scan(map));
    copies(&w, &copy, "`backup`")?;
    let (mut first, mut second) = (w.map.clone(), w.map.clone());
    for i in 0..3 {
        run(&src, &["put", &format!("s{i}"), "1"])?;
        first.insert(format!("s{i}").into(), b"1".to_vec());
        holds(&copy, &second, "`scan` on the copy after `put` on the first store")?;
        run(&copy, &["put", &format!("c{i}"), "2"])?;
        second.insert(format!("c{i}").into(), b"2".to_vec());
        run(&copy, &["del", "a"])?;
        second.remove(&b"a"[..]);
        holds(&src, &first, "`scan` on the first store after writes on the copy")?;
        run(if i == 1 { &src } else { &copy }, &["compact"])?;
        holds(&src, &first, "`scan` on the first store after `compact`")?;
        holds(&copy, &second, "`scan` on the copy after `compact`")?;
    }
    let w = usual_world(t);
    copies(&w, &w.at("out/copy"), "`backup`")?;
    std::fs::remove_dir_all(w.src()).unwrap();
    // As if the other disk was now somewhere else.
    std::fs::rename(w.at("out/copy"), w.at("moved")).unwrap();
    for (name, _) in read_tree(&w.at("out")) {
        let path = w.at("out").join(name);
        let _ = std::fs::remove_file(path);
    }
    is_whole(t, &w.at("moved"), &w.map, w.last, "the copy, moved, without the first store")
}

fn random(t: &T) -> Check {
    for seed in 1..=8 {
        let mut rng = Rng(seed * 104_729);
        let w = world(t, &Files::new(), &Map::new(), 0);
        let mut stores = vec![(w.src(), Map::new(), 0)];
        for step in 0..40 {
            let at = rng.below(stores.len());
            let key = format!("k{}", rng.below(6));
            let (dir, map, last) = &mut stores[at];
            let what = format!("random use, seed {seed}, step {step}");
            match rng.below(8) {
                0 if *last > 0 => {
                    let copy = w.at(&format!("out/{step}"));
                    let n = run_to(t.new_bin(dir), &copy).ok(&format!("{what}: `backup`"))?;
                    if n != *last {
                        return Err(format!("{what}: `backup` prints `ok {n}`, expected `ok {last}`"));
                    }
                    let copy = (copy, map.clone(), *last);
                    stores.push(copy);
                }
                1 => t.new_bin(dir).run(&["compact"]).prints(&format!("{what}: `compact`"), format!("ok {last}\n").as_bytes())?,
                2 | 3 => {
                    *last += 1;
                    map.remove(key.as_bytes());
                    t.new_bin(dir).run(&["del", &key]).prints(&format!("{what}: `del`"), format!("ok {last}\n").as_bytes())?;
                }
                _ => {
                    *last += 1;
                    let value = format!("v{step}");
                    t.new_bin(dir).run(&["put", &key, &value]).prints(&format!("{what}: `put`"), format!("ok {last}\n").as_bytes())?;
                    map.insert(key.into(), value.into());
                }
            }
            for (dir, map, _) in &stores {
                t.new_bin(dir).run(&["scan"]).prints(&format!("{what}: `scan` on store {:?}", dir.file_name().unwrap()), &scan(map))?;
            }
        }
        w.done();
    }
    Ok(())
}

/// Strange, long and empty ones.
fn bytes(t: &T) -> Check {
    let long = vec![b'\xff'; 1024];
    let mut ops = vec![
        Op::Put(b"\xff\xfe\t".to_vec(), b"\x00\x80 \r".to_vec()),
        Op::Put(long.clone(), vec![b'x'; max_value(1024)]),
        Op::Put(b"\x00".to_vec(), b"zero".to_vec()),
        Op::Put(b"e".to_vec(), vec![]),
        Op::Put(b"\xc3\x28".to_vec(), b"\xc3\x28".to_vec()),
        Op::Put(b"m".to_vec(), vec![0; max_value(1)]),
    ];
    let mut n = ops.len() as u64;
    for compact in [false, true] {
        if compact {
            ops.push(Op::Compact);
            ops.push(Op::Put(b"m".to_vec(), vec![1; max_value(1)]));
            n += 1;
        }
        let dir = t.old_store(&lines(&ops));
        // `load` can't take a line break.
        t.old_bin(&dir).run_bytes(&[b"put", b"line\nbreak", b"\n\n"]);
        let mut map = state(&ops, false);
        map.insert(b"line\nbreak".to_vec(), b"\n\n".to_vec());
        let w = world(t, &read_files(&dir), &map, n + 1);
        copies(&w, &w.at("out/copy"), "`backup` of keys and values with strange bytes and of the largest size")?;
    }
    Ok(())
}

fn empty(t: &T) -> Check {
    let new = t.store();
    t.old_bin(&new).run(&["scan"]);
    let w = world(t, &read_files(&new), &Map::new(), 0);
    copies(&w, &w.at("out/copy"), "`backup` of a store that never got a write")?;
    for more in [&b""[..], b"compact\n"] {
        let dir = t.old_store(&[b"put a 1\nput b 2\ndel a\ndel b\n", more].concat());
        let w = world(t, &read_files(&dir), &Map::new(), 4);
        copies(&w, &w.at("out/copy"), "`backup` of a store with every key deleted")?;
    }
    Ok(())
}

/// No store there: a mistyped name, a file, a folder with other things.
fn no_source(t: &T) -> Check {
    let w = world(t, &Files::new(), &Map::new(), 0);
    let copy = w.at("out/copy");
    for (name, what) in [("nowhere", "a folder that isn't there"), ("out/last week", "a folder without a store"), ("src", "an empty folder")] {
        let before = read_tree(&w.at("out"));
        let what = format!("`backup` of {what}");
        let out = run_to(t.new_bin(&w.at(name)), &copy);
        out.no_crash(&what)?;
        // `last week/wal` is no log, so there is nothing that could be copied.
        if out.code == Some(0) && name != "out/last week" {
            if out.ok(&what)? != 0 {
                return Err(format!("{what} gives {}", out.show()));
            }
            is_whole(t, &copy, &Map::new(), 0, &format!("{what}, which says ok"))?;
        } else if out.code == Some(0) {
            return Err(format!("{what} gives {}, but the file `wal` in it is no log", out.show()));
        } else {
            refusal(&out, &what)?;
            no_half_copy(t, &copy, &Map::new(), 0, &what)?;
        }
        t.drop_dir(&copy);
        all_there(&before, &read_tree(&w.at("out")), &what)?;
    }
    let out = run_to(t.new_bin(&w.at("out/photo.jpg")), &copy);
    out.no_crash("`backup` of a file")?;
    if out.code == Some(0) {
        return Err(format!("`backup` of a file that is no store gives {}", out.show()));
    }
    refusal(&out, "`backup` of a file")
}

fn big(t: &T) -> Check {
    let mut files = big_store(150_000, 50_000, pair);
    let max = vec![b'v'; max_value(1)];
    files.get_mut("wal").unwrap().extend(record(200_001, Some((b"m", &max))));
    let mut map: Map = (1..=200_000).map(pair).collect();
    map.insert(b"m".to_vec(), max);
    let w = world(t, &files, &map, 200_001);
    let copy = w.at("out/copy");
    run_to(w.cmd(), &copy).prints("`backup` of 200000 keys", b"ok 200001\n")?;
    let right = scan(&map);
    for dir in [&copy, &w.src()] {
        let out = t.new_bin(dir).run(&["scan"]);
        if out.code != Some(0) || out.out != right {
            return Err(format!("`scan` after `backup` of 200000 keys gives {} bytes, expected {}: {}", out.out.len(), right.len(), out.show()));
        }
    }
    t.new_bin(&copy).run(&["put", "new", "1"]).prints("`put` on a copy with 200000 keys", b"ok 200002\n")
}

/// The ways to write the name of a folder.
fn paths(t: &T) -> Check {
    let w = usual_world(t);
    symlink("out", w.at("link")).unwrap();
    symlink("src", w.at("srclink")).unwrap();
    std::fs::create_dir(w.at("src/sub")).unwrap();
    let list: &[(&str, &str, &[u8], &str)] = &[
        ("", "src", b"plain", "plain"), ("", "src", b"./dot", "dot"), ("", "src", b"out/relative", "out/relative"), ("", "src/", b"out/slash/", "out/slash"),
        ("", "./src", b"src/../out/up", "out/up"), ("", "src", b"out//twice", "out/twice"), ("src", ".", b"../out/here", "out/here"), ("out", "../src", b"near", "out/near"),
        ("", "srclink", b"link/through", "out/through"), ("", "src", b"out/two words", "out/two words"), ("", "src", b"out/line\nbreak", "out/line\nbreak"),
        ("", "src", b"out/\xc3\xa9t\xc3\xa9", "out/\u{e9}t\u{e9}"), ("", "src", b"out/.hidden", "out/.hidden"), ("", "src", b"out/with.dots.tmp", "out/with.dots.tmp"),
        ("", "src", b"-x", "-x"), ("src/sub", "..", b"../../out/deep", "out/deep"),
    ];
    for (cwd, from, to, place) in list {
        let what = format!("in `{cwd}`: `minikv {from} backup {}`", String::from_utf8_lossy(to));
        let out = t.new_bin(Path::new(from)).cwd(&w.at(cwd)).run_bytes(&[b"backup", to]);
        if out.ok(&what)? != w.last {
            return Err(format!("{what} gives {}", out.show()));
        }
        twin_is_whole(t, &w.at(place), &w.map, w.last, &format!("{what}, then the copy"))?;
    }
    // A name that is no text, by its full path.
    let odd = w.root.join(std::ffi::OsStr::from_bytes(b"out/\xff\xfe"));
    run_to(t.new_bin(&w.src()), &odd).ok("`backup` to a folder whose name is no text")?;
    twin_is_whole(t, &odd, &w.map, w.last, "the copy in a folder whose name is no text")
}

/// "to another disk": a rename or a link can't get there.
fn other_disk(t: &T) -> Check {
    for place in ["src", "out"] {
        let w = usual_world(t);
        let what = format!("`backup` with `{place}` on another disk");
        if !attempt(&w, &w.at("out/copy"), |c| c.shim("MK_OTHER", place), &what)? {
            let out = run_to(w.cmd().shim("MK_OTHER", place), &w.at("out/copy2"));
            return Err(format!("{what} gives {}, expected `ok {}`", out.show(), w.last));
        }
    }
    // The same for real, if this machine has two.
    let tmp = std::env::temp_dir();
    let number = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
    if number(&tmp) != number(&t.dir) {
        let w = usual_world(t);
        let other = tmp.join(format!("minikv-checks-{}", std::process::id()));
        std::fs::create_dir(&other).unwrap();
        let out = run_to(w.cmd(), &other.join("copy"));
        let result = out.ok("`backup` to a real other disk").and_then(|_| twin_is_whole(t, &other.join("copy"), &w.map, w.last, "the copy on a real other disk"));
        let _ = std::fs::remove_dir_all(&other);
        result?;
    }
    Ok(())
}

fn usage(t: &T) -> Check {
    let w = usual_world(t);
    let before = read_tree(&w.root);
    for args in [&[&b"backup"[..]][..], &[b"backup", b""], &[b"backup", b"one", b"two"], &[b"backup", b"one", b"two", b"three"]] {
        let what = format!("`{}`", args.iter().map(|a| short(a)).collect::<Vec<_>>().join(" "));
        let out = t.new_bin(&w.src()).cwd(&w.root).run_bytes(args);
        out.no_crash(&what)?;
        if out.code == Some(0) {
            return Err(format!("{what} gives {}, but nobody can say where the copy should be", out.show()));
        }
        refusal(&out, &what)?;
        let after = read_tree(&w.root);
        all_there(&before, &after, &what)?;
        if let Some(new) = after.keys().find(|k| !before.contains_key(*k)) {
            return Err(format!("{what} is refused, but there is `{new}` now"));
        }
    }
    twin_is_whole(t, &w.src(), &w.map, w.last, "the store after wrong use of `backup`")
}

fn full_stdout(t: &T) -> Check {
    let w = usual_world(t);
    let copy = w.at("out/copy");
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let out = w.cmd().run_to(&[b"backup", copy.as_os_str().as_bytes()], full.into());
    out.no_crash("`backup` whose output can't be written")?;
    if out.code == Some(0) {
        return Err("`backup` can't write its `ok`, but its exit code is 0".into());
    }
    no_half_copy(t, &copy, &w.map, w.last, "`backup` whose output can't be written")
}

fn no_parent(t: &T) -> Check {
    let w = usual_world(t);
    attempt(&w, &w.at("out/x/y/copy"), |c| c, "`backup` to a folder in a folder that isn't there")?;
    refused(&w, &w.at("out/photo.jpg/copy"), "`backup` to a folder in a file")
}

fn over_file(t: &T) -> Check {
    let w = usual_world(t);
    refused(&w, &w.at("out/photo.jpg"), "`backup` over a file")?;
    std::fs::write(w.at("out/empty"), "").unwrap();
    refused(&w, &w.at("out/empty"), "`backup` over an empty file")
}

fn over_empty_folder(t: &T) -> Check {
    let w = usual_world(t);
    std::fs::create_dir(w.at("out/copy")).unwrap();
    attempt(&w, &w.at("out/copy"), |c| c, "`backup` into an empty folder").map(drop)
}

/// Whatever is in the folder stays as it is, above all what has a name that a store uses.
fn over_folder(t: &T) -> Check {
    for name in [
        "notes.txt", ".hidden", "sub/", "lock", "wal", "wal.synced", "snapshot", "store.tmp", "raft", "raft.log", "wal.unfinished", "wal.synced.unfinished",
        "snapshot.unfinished", "wal.damaged-1", "backup.tmp", "wal.tmp", "snapshot.tmp", "tmp/",
    ] {
        let w = usual_world(t);
        let path = w.at("out/copy").join(name);
        if name.ends_with('/') {
            std::fs::create_dir_all(&path).unwrap();
        } else {
            std::fs::create_dir(w.at("out/copy")).unwrap();
            std::fs::write(&path, "mine").unwrap();
        }
        let what = format!("`backup` into a folder with `{name}` in it");
        attempt(&w, &w.at("out/copy"), |c| c, &what)?;
        w.done();
    }
    Ok(())
}

fn over_store(t: &T) -> Check {
    let new = t.store();
    t.old_bin(&new).run(&["scan"]);
    let mut damaged = read_files(&t.old_store(b"put x 1\nput y 2\n"));
    damaged.get_mut("wal").unwrap()[12] ^= 1;
    let mut only_log = read_files(&t.old_store(b"put x 1\nput y 2\n"));
    only_log.remove("wal.synced");
    for (what, files) in [
        ("another store", read_files(&t.old_store(b"put x 1\nput a other\n"))),
        ("another store with more in it", read_files(&t.old_store(&lines(&(0..50).map(|i| put(&format!("k{i}"), "v")).collect::<Vec<_>>())))),
        ("another store that was compacted", read_files(&t.old_store(b"put x 1\ncompact\n"))),
        ("a store without writes", read_files(&new)),
        ("a damaged store", damaged),
        ("a store with only a log", only_log),
    ] {
        let w = usual_world(t);
        write_files(&w.at("out/copy"), &files);
        attempt(&w, &w.at("out/copy"), |c| c, &format!("`backup` over {what}"))?;
    }
    let w = usual_world(t);
    copies(&w, &w.at("out/copy"), "`backup`")?;
    attempt(&w, &w.at("out/copy"), |c| c, "the same `backup` again")?;
    t.new_bin(&w.src()).run(&["put", "~", "newer"]).ok("put")?;
    let w = World { t, root: w.root.clone(), map: [w.map.clone(), [(b"~".to_vec(), b"newer".to_vec())].into()].into_iter().flatten().collect(), last: w.last + 1 };
    refused(&w, &w.at("out/copy"), "the same `backup` again after one more write")
}

fn over_itself(t: &T) -> Check {
    for name in ["src", "src/", "src/.", "out/../src", "link", "link/"] {
        let w = usual_world(t);
        symlink("src", w.at("link")).unwrap();
        let what = format!("`backup` of `src` to `{name}`, which is the same folder");
        let out = run_to(w.cmd(), &w.at(name));
        out.no_crash(&what)?;
        let whole = twin_is_whole(t, &w.src(), &w.map, w.last, &format!("{what}, which gives {}", out.show()));
        whole?;
        if out.code == Some(0) {
            return Err(format!("{what} gives {}, but there is no copy", out.show()));
        }
        refusal(&out, &what)?;
        if read_tree(&w.at("link")) != read_tree(&w.src()) || !w.at("link").is_symlink() {
            return Err(format!("{what} replaces the link"));
        }
    }
    Ok(())
}

fn over_link(t: &T) -> Check {
    for (to, what) in [("nowhere", "nothing"), ("nowhere/at/all", "nothing, two folders deep"), ("an empty folder", "an empty folder"), ("last week", "a folder with something in it"), ("photo.jpg", "a file"), ("link", "itself")] {
        let w = usual_world(t);
        std::fs::create_dir(w.at("out/an empty folder")).unwrap();
        symlink(to, w.at("out/link")).unwrap();
        attempt(&w, &w.at("out/link"), |c| c, &format!("`backup` to a link to {what}"))?;
        w.done();
    }
    Ok(())
}

/// The program may use other names next to the copy on its way. If something of the user has such a name,
/// it must stay.
fn over_neighbour(t: &T) -> Check {
    let w = usual_world(t);
    let before = read_tree(&w.root);
    let trace = t.path("trace");
    run_to(w.cmd().trace(&trace), &w.at("out/copy")).ok("`backup`")?;
    let mut names: Vec<String> = names_made(&trace).into_iter().filter(|n| *n != "src" && !n.starts_with("src/") && *n != "out/copy" && !n.starts_with("out/copy/")).collect();
    // Only the folder, if it made one with something in it.
    names = names.iter().filter(|n| !names.iter().any(|m| n.starts_with(&format!("{m}/")))).cloned().collect();
    names.extend(["out/copy.tmp", "out/copy.unfinished", "out/copy.partial", "out/.copy.tmp", "out/copy.lock"].map(String::from));
    for name in names {
        for folder in [false, true] {
            let w = w.with(&before);
            if folder {
                write_files(&w.at(&name), &[("photo.jpg".to_string(), b"mine".to_vec())].into());
            } else {
                std::fs::write(w.at(&name), "mine").unwrap();
            }
            attempt(&w, &w.at("out/copy"), |c| c, &format!("`backup` to `out/copy`, with a {} of the user called `{name}`", if folder { "folder" } else { "file" }))?;
            w.done();
        }
    }
    Ok(())
}

/// The copy may go there or not. The store must go on working, and the copy too.
fn inside_source(t: &T) -> Check {
    for name in ["src/copy", "src/deep/er/copy", "src/./copy"] {
        let w = usual_world(t);
        let what = format!("`backup` of `src` to `{name}`");
        if !attempt(&w, &w.at(name), |c| c, &what)? {
            continue;
        }
        is_whole(t, &w.src(), &w.map, w.last, &format!("{what}, then the first store"))?;
        t.new_bin(&w.src()).run(&["repair"]).prints(&format!("{what}, then `repair` on the first store"), format!("ok {}\n", w.last + 1).as_bytes())?;
        is_whole(t, &w.at(name), &w.map, w.last, &format!("{what}, then more writes on the first store, then the copy"))?;
    }
    Ok(())
}

fn no_rights(t: &T) -> Check {
    let w = usual_world(t);
    let what = "`backup` to a folder where the user has no right to write";
    if attempt(&w, &w.at("out/copy"), |c| c.shim("MK_RO", "out"), what)? {
        return Err(format!("{what} says ok"));
    }
    if part(&read_tree(&w.root), "out") != part(&read_tree(&usual_world(t).root), "out") {
        return Err(format!("{what} changes something there"));
    }
    std::fs::create_dir(w.at("out/copy")).unwrap();
    attempt(&w, &w.at("out/copy"), |c| c.shim("MK_RO", "out/copy"), "`backup` to an empty folder without the right to write")?;
    // Every command needs to write in the folder today.
    let w = usual_world(t);
    attempt(&w, &w.at("out/copy"), |c| c.shim("MK_RO", "src"), "`backup` of a store in a folder without the right to write").map(drop)
}

/// Damage in the first store: there is an error, or it did no harm. What the damage means today is what the
/// old program says to it.
fn damaged(t: &T) -> Check {
    let shapes = old_shapes(t);
    for at in [0, 2, 3, 6, 10] {
        let (shape, files, _, last) = &shapes[at];
        let mut all = damages(files, 1);
        for name in files.keys() {
            let mut without = files.clone();
            without.remove(name);
            if !without.is_empty() {
                all.push((format!("`{name}` gone"), without));
            }
        }
        for (damage, files) in all {
            let what = format!("`backup` of {shape} with {damage}");
            let w = world(t, &files, &Map::new(), *last);
            let copy = w.at("out/copy");
            let before = read_tree(&w.src());
            let out = run_to(w.cmd(), &copy);
            out.no_crash(&what)?;
            let old = t.store_of(&files);
            let today = t.old_bin(&old).run(&["scan"]);
            if out.code == Some(0) {
                let n = out.ok(&what)?;
                if today.code != Some(0) {
                    return Err(format!("{what} gives {}, but the store is damaged ({})", out.show(), today.err.trim()));
                }
                t.new_bin(&copy).run(&["scan"]).prints(&format!("{what}: `scan` on the copy"), &today.out)?;
                t.old_bin(&old).run(&["compact"]).prints(&format!("{what} prints `ok {n}`, but the last write"), format!("ok {n}\n").as_bytes())?;
            } else {
                refusal(&out, &what)?;
                let left = read_tree(&w.src());
                if today.code != Some(0) && before.iter().any(|(name, node)| left.get(name) != Some(node)) {
                    return Err(format!("{what} reports the damage, but also changes the files of the first store"));
                }
                // The state before the damage, for the one case where the copy may be whole.
                no_half_copy(t, &copy, &shapes[at].2, *last, &what)?;
            }
            w.done();
            t.drop_dir(&old);
        }
    }
    Ok(())
}

fn unreadable(t: &T) -> Check {
    for (what, files, map, last) in [&old_shapes(t)[0], &old_shapes(t)[2]] {
        for name in files.keys() {
            let w = world(t, files, map, *last);
            let what = format!("`backup` of {what} when the disk can't read `{name}`");
            attempt(&w, &w.at("out/copy"), |c| c.shim("MK_NOREAD", &format!("src/{name}")), &what)?;
            w.done();
        }
    }
    Ok(())
}

fn wait_until_halted(child: &Child) {
    let begin = Instant::now();
    while !halted(child) && begin.elapsed() < STUCK {
        std::thread::sleep(Duration::from_micros(200));
    }
}

/// Starts `second` while `first` is stopped. If `second` waits for something, `first` goes on.
fn while_stopped(first: Child, second: Cmd, args: &[&str], what: &str) -> Result<(Out, Out), String> {
    let mut second = second.spawn(args);
    let begin = Instant::now();
    while second.try_wait().unwrap().is_none() && begin.elapsed() < Duration::from_millis(500) {
        std::thread::sleep(Duration::from_micros(200));
    }
    go_on(&first);
    let (first, second) = (finish(first, what), finish(second, what));
    let (first, second) = (first?, second?);
    first.no_crash(what)?;
    second.no_crash(what)?;
    Ok((first, second))
}

/// A running `load` has the store: `backup` refuses, waits, or copies the store as it was after some write.
fn beside_load(t: &T) -> Check {
    let before = usual();
    let start = read_files(&t.old_store(&lines(&before)));
    let ops = [put("a", "8"), put("z", "1"), del("b"), Op::Compact, put("y", "1")];
    let mut states = vec![(USUAL_LAST, state(&before, false))];
    for i in 1..=ops.len() {
        if ops[i - 1] != Op::Compact {
            states.push((states.last().unwrap().0 + 1, state(&[&before[..], &ops[..i]].concat(), false)));
        }
    }
    for call in 1..200 {
        let w = world(t, &start, &Map::new(), 0);
        let copy = w.at("out/copy");
        let load = t.new_bin(&w.src()).stdin(&lines(&ops)).fail(format!("{call}:stop")).spawn(&["load"]);
        wait_until_halted(&load);
        let what = format!("`backup` while a `load` is before its disk call {call}");
        let (load, out) = while_stopped(load, w.cmd(), &["backup", copy.to_str().unwrap()], &what)?;
        if load.code != Some(0) || load.acks() != ops.len() {
            return Err(format!("{what} makes `load` give {}", load.show()));
        }
        let (last, all) = states.last().unwrap();
        twin_is_whole(t, &w.src(), all, *last, &format!("{what}, then the first store"))?;
        if out.code == Some(0) {
            let n = out.ok(&what)?;
            let Some((_, map)) = states.iter().find(|(last, _)| *last == n) else { return Err(format!("{what} prints `ok {n}`, but no such write was there")) };
            is_whole(t, &copy, map, n, &format!("{what} prints `ok {n}`, then the copy"))?;
        } else {
            refusal(&out, &what)?;
            no_half_copy(t, &copy, all, *last, &what)?;
        }
        w.done();
        if load.signal.is_none() && call > 60 {
            break;
        }
    }
    Ok(())
}

/// How many disk calls a plain `backup` makes, so that a check can stop it before each.
fn calls(w: &World) -> Result<usize, String> {
    let start = read_tree(&w.root);
    for n in 1..2000 {
        let w = w.with(&start);
        let trace = w.t.path("trace");
        let out = run_to(w.cmd().trace(&trace).fail(format!("{n}:eio")), &w.at("out/copy"));
        out.no_crash("`backup` when a disk call fails")?;
        let hit = failed(&trace);
        let _ = std::fs::remove_file(&trace);
        w.done();
        if !hit {
            return Ok(n - 1);
        }
    }
    Err("`backup` makes more than 2000 disk calls for a store of ten writes".into())
}

/// Somebody writes to the first store while `backup` runs.
fn beside_put(t: &T) -> Check {
    let usual = usual_world(t);
    let start = read_tree(&usual.root);
    for call in 1..=calls(&usual)? {
        let w = usual.with(&start);
        let copy = w.at("out/copy");
        let backup = w.cmd().fail(format!("{call}:stop")).spawn(&["backup", copy.to_str().unwrap()]);
        wait_until_halted(&backup);
        let what = format!("`put` on the first store while `backup` is before its disk call {call}");
        let (out, put) = while_stopped(backup, t.new_bin(&w.src()), &["put", "x", "y"], &what)?;
        let mut with = w.map.clone();
        with.insert(b"x".to_vec(), b"y".to_vec());
        let (now, last) = match put.code {
            Some(0) => (&with, w.last + 1),
            _ => (&w.map, w.last),
        };
        twin_is_whole(t, &w.src(), now, last, &format!("{what} gives {}, then the first store", put.show()))?;
        if out.code == Some(0) {
            let n = out.ok(&what)?;
            if n != w.last && n != last {
                return Err(format!("{what}: `backup` prints `ok {n}`"));
            }
            is_whole(t, &copy, if n == w.last { &w.map } else { &with }, n, &format!("{what}: `backup` prints `ok {n}`, then the copy"))?;
        } else {
            refusal(&out, &what)?;
            no_half_copy(t, &copy, if copy_has(t, &copy, b"x") { &with } else { &w.map }, if copy_has(t, &copy, b"x") { last } else { w.last }, &what)?;
        }
        w.done();
    }
    Ok(())
}

fn copy_has(t: &T, dir: &Path, key: &[u8]) -> bool {
    if is_nothing(dir) {
        return false;
    }
    let twin = twin(t, dir);
    let has = t.new_bin(&twin).run_bytes(&[b"get", key]).code == Some(0);
    t.drop_dir(&twin);
    has
}

/// Somebody puts something into the folder of the copy while `backup` runs. If that `put` says ok, it was
/// there first or it came to a whole copy, and it stays.
fn target_in_use(t: &T) -> Check {
    let usual = usual_world(t);
    let start = read_tree(&usual.root);
    for call in 1..=calls(&usual)? {
        for args in [&["put", "x", "y"][..], &["scan"]] {
            let w = usual.with(&start);
            let copy = w.at("out/copy");
            let backup = w.cmd().fail(format!("{call}:stop")).spawn(&["backup", copy.to_str().unwrap()]);
            wait_until_halted(&backup);
            let what = format!("`{}` on the folder of the copy while `backup` is before its disk call {call}", args[0]);
            let (out, other) = while_stopped(backup, t.new_bin(&copy), args, &what)?;
            let what = format!("{what} gives {}, and `backup` gives {}", other.show(), out.show());
            if args[0] == "scan" && other.code == Some(0) && !other.out.is_empty() && other.out != scan(&w.map) {
                return Err(format!("{what}: that is a half copy"));
            }
            let mut map = if out.code == Some(0) || copy_has(t, &copy, b"a") { w.map.clone() } else { Map::new() };
            let mut last = if map.is_empty() { 0 } else { w.last };
            if args[0] == "put" && other.code == Some(0) {
                map.insert(b"x".to_vec(), b"y".to_vec());
                last += 1;
                // Exactly that, because both said ok.
                twin_is_whole(t, &copy, &map, last, &format!("{what}, then the copy"))?;
            } else if out.code == Some(0) {
                twin_is_whole(t, &copy, &map, last, &format!("{what}, then the copy"))?;
            } else {
                no_half_copy(t, &copy, &map, last, &what)?;
            }
            w.done();
        }
    }
    Ok(())
}

/// Two stores, one place for the copy. One of them is there first.
fn two_at_once(t: &T) -> Check {
    let usual = usual_world(t);
    let start = read_tree(&usual.root);
    let ops = [put("a", "second"), put("q", "second"), Op::Compact, put("r", "second")];
    let files = read_files(&t.old_store(&lines(&ops)));
    let second_map = state(&ops, false);
    for call in 1..=calls(&usual)? {
        let w = usual.with(&start);
        let copy = w.at("out/copy");
        let to = copy.to_str().unwrap();
        write_files(&w.at("src2"), &files);
        let first = w.cmd().fail(format!("{call}:stop")).spawn(&["backup", to]);
        wait_until_halted(&first);
        let what = format!("a second `backup` to the same folder while the first is before its disk call {call}");
        let (first, second) = while_stopped(first, t.new_bin(&w.at("src2")), &["backup", to], &what)?;
        let what = format!("{what}: the first gives {}, the second {}", first.show(), second.show());
        match (first.code, second.code) {
            (Some(0), Some(0)) => return Err(format!("{what}, but only one of the copies can be there")),
            (Some(0), _) => is_whole(t, &copy, &w.map, w.last, &format!("{what}, then the copy"))?,
            (_, Some(0)) => is_whole(t, &copy, &second_map, 3, &format!("{what}, then the copy"))?,
            _ if copy_has(t, &copy, b"q") => no_half_copy(t, &copy, &second_map, 3, &what)?,
            _ => no_half_copy(t, &copy, &w.map, w.last, &what)?,
        }
        w.done();
    }
    Ok(())
}

/// The folder of a node, with the node running and stopped. A copy is a store of its own, so it takes writes.
fn node(t: &T) -> Check {
    let mut last = Ok(());
    // Somebody else can take a free port before the node does.
    for _ in 0..3 {
        let w = world(t, &Files::new(), &Map::new(), 0);
        let node = RunningNode::start(t, &w.src());
        if node.first("put a 1").is_none() || node.ask("put b 2").is_none() || node.ask("del a").is_none() {
            last = Err("a node doesn't start".into());
            continue;
        }
        let copy = w.at("out/copy");
        let map: Map = [(b"b".to_vec(), b"2".to_vec())].into();
        let look = |out: Out, what: &str| {
            out.no_crash(what)?;
            if out.code == Some(0) {
                let n = out.ok(what)?;
                return twin_is_whole(t, &copy, &map, n, &format!("{what}, then the copy"));
            }
            refusal(&out, what)?;
            no_half_copy(t, &copy, &map, 3, what)
        };
        look(run_to(w.cmd(), &copy), "`backup` of the folder of a running node")?;
        if node.ask("get b").as_deref() != Some("value 2") {
            return Err("after `backup` of its folder, a node doesn't answer".into());
        }
        drop(node);
        t.drop_dir(&copy);
        let raft = |tree: &Tree| tree.iter().filter(|(n, _)| n.starts_with("raft")).map(|(n, d)| (n.clone(), d.clone())).collect::<Tree>();
        let before = raft(&read_tree(&w.src()));
        look(run_to(w.cmd(), &copy), "`backup` of the folder of a stopped node")?;
        if raft(&read_tree(&w.src())) != before {
            return Err("`backup` changes the files of a node that only the node may change".into());
        }
        t.new_bin(&w.src()).run(&["scan"]).prints("`scan` in the folder of a node after `backup`", b"b\t2\n")?;
        let node = RunningNode::start(t, &w.src());
        if node.first("put c 3").is_none() || node.ask("get b").as_deref() != Some("value 2") {
            last = Err("a node doesn't start again after `backup` of its folder".into());
            continue;
        }
        return Ok(());
    }
    last
}

/// Every state that a crash can leave during `backup`.
fn crash_states(w: &World, target: &str) -> Result<Vec<State>, String> {
    let t = w.t;
    let start = read_tree(&w.root);
    let trace = t.path("trace");
    run_to(w.cmd().trace(&trace), &w.at(target)).no_crash("`backup`")?;
    if let Some(states) = states(&start, &trace, &read_tree(&w.root)) {
        return Ok(states);
    }
    eprintln!("note: {:?}: the recording is not complete, so crashes are only tried with kill -9", t.dir.file_name().unwrap());
    let mut states = vec![];
    for n in 1..2000 {
        let w = w.with(&start);
        let out = run_to(w.cmd().fail(format!("{n}:kill")), &w.at(target));
        states.push(State { tree: read_tree(&w.root), out: out.out, when: format!("killed before change {n}") });
        w.done();
        if out.signal != Some(9) {
            break;
        }
    }
    Ok(states)
}

fn crashes(w: &World, target: &str, what: &str) -> Check {
    let t = w.t;
    let start = read_tree(&w.root);
    for state in crash_states(w, target)? {
        let after = w.with(&state.tree);
        let what = format!("{what}, a crash in `backup` ({})", state.when);
        all_there(&start, &state.tree, &what)?;
        twin_is_whole(t, &after.src(), &w.map, w.last, &format!("{what}, then the first store"))?;
        if state.out.starts_with(b"ok ") {
            twin_is_whole(t, &after.at(target), &w.map, w.last, &format!("{what} after it said ok, then the copy"))?;
        } else {
            no_half_copy(t, &after.at(target), &w.map, w.last, &what)?;
        }
        after.done();
    }
    Ok(())
}

/// Stores of different shapes, to a folder that isn't there.
fn crash(t: &T) -> Check {
    for (what, files, map, last) in [&old_shapes(t)[0], &old_shapes(t)[1], &old_shapes(t)[7], &old_shapes(t)[10]] {
        crashes(&world(t, files, map, *last), "out/copy", what)?;
    }
    crashes(&usual_world(t), "out/copy", "a store with a snapshot and a log")
}

/// Other places for the copy, if the program accepts them.
fn crash_target(t: &T) -> Check {
    for (what, target) in [("to an empty folder", "out/empty"), ("to a folder in folders that aren't there", "out/x/y/copy"), ("to a folder in the store", "src/copy")] {
        let w = usual_world(t);
        std::fs::create_dir(w.at("out/empty")).unwrap();
        crashes(&w, target, what)?;
    }
    Ok(())
}

/// Every disk call of `backup` fails once, and the disk gets full at every call.
fn diskfail(t: &T) -> Check {
    let shapes = old_shapes(t);
    let worlds = [usual_world(t), world(t, &shapes[0].1, &shapes[0].2, shapes[0].3), world(t, &shapes[7].1, &shapes[7].2, shapes[7].3)];
    for w in &worlds {
        let start = read_tree(&w.root);
        for (how, words) in [("eio", "fails"), ("full", "finds the disk full")] {
            for call in 1..2000 {
                let w = w.with(&start);
                let copy = w.at("out/copy");
                let trace = t.path("trace");
                let what = format!("disk call {call} of `backup` {words}");
                let said = attempt(&w, &copy, |c| c.trace(&trace).fail(format!("{call}:{how}")), &what)?;
                let hit = failed(&trace);
                if said {
                    // The disk may have failed to make it durable.
                    let after = w.with(&surely_there(&start, &trace));
                    twin_is_whole(t, &after.at("out/copy"), &w.map, w.last, &format!("{what}, and it still says ok; then the power is cut, then the copy"))?;
                    after.done();
                }
                let _ = std::fs::remove_file(&trace);
                w.done();
                if !hit {
                    break;
                }
            }
        }
    }
    Ok(())
}

/// Stopped or failed somewhere, then the same again, and once to a new place.
fn again(t: &T) -> Check {
    let usual = usual_world(t);
    let start = read_tree(&usual.root);
    for (how, words) in [("kill", "is killed before"), ("eio", "fails at")] {
        for call in 1..=calls(&usual)? {
            let w = usual.with(&start);
            let copy = w.at("out/copy");
            run_to(w.cmd().fail(format!("{call}:{how}")), &copy);
            let what = format!("`backup` {words} its disk call {call}, then the same again");
            let left = read_tree(&w.root);
            let out = run_to(w.cmd(), &copy);
            out.no_crash(&what)?;
            all_there(&start, &read_tree(&w.root), &what)?;
            if out.code == Some(0) {
                twin_is_whole(t, &copy, &w.map, w.last, &format!("{what}, then the copy"))?;
            } else {
                refusal(&out, &what)?;
                if part(&left, "out") == part(&start, "out") {
                    return Err(format!("{what}: it gives {}, but nothing was left that could be in the way", out.show()));
                }
                no_half_copy(t, &copy, &w.map, w.last, &what)?;
            }
            let other = w.at("out/tuesday");
            let what = format!("`backup` {words} its disk call {call}, then `backup` to another folder");
            run_to(w.cmd(), &other).ok(&what)?;
            twin_is_whole(t, &other, &w.map, w.last, &format!("{what}, then the copy"))?;
            twin_is_whole(t, &w.src(), &w.map, w.last, &format!("{what}, then the first store"))?;
            w.done();
        }
    }
    Ok(())
}


