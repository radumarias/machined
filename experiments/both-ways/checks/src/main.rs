//! `checks <count|expiry|repair> <new minikv> <old minikv> [part of a check's id]`

mod count;
mod crash;
mod expiry;
mod harness;
mod model;
mod repair;
mod shared;

use harness::*;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Instant;

/// The checks that run at the same time. Each has at most the program and itself busy.
const WORKERS: usize = 4;

fn stop(why: &str) -> ! {
    eprintln!("checks: {why}");
    std::process::exit(4)
}

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (case, new, old, only) = match &args[..] {
        [case, new, old] => (case, new, old, ""),
        [case, new, old, only] => (case, new, old, &only[..]),
        _ => stop("usage: checks <count|expiry|repair> <new minikv> <old minikv> [part of an id]"),
    };
    let own: &[(&str, fn(&T) -> Check)] = match &case[..] {
        "count" => count::ALL,
        "expiry" => expiry::ALL,
        "repair" => repair::ALL,
        _ => stop("the cases are count, expiry and repair"),
    };
    let checks: Vec<_> = own.iter().chain(shared::ALL).filter(|(id, _)| id.contains(only)).collect();

    // In memory if possible, because the checks make tens of thousands of small files.
    let base = Some(PathBuf::from("/dev/shm")).filter(|p| p.is_dir()).unwrap_or_else(std::env::temp_dir);
    let root = Root(base.join(format!("minikv-checks-{}", std::process::id())));
    std::fs::create_dir_all(&root.0).unwrap();
    let full = |p: &str| std::fs::canonicalize(p).unwrap_or_else(|e| stop(&format!("{p}: {e}")));
    let env = Env { new: full(new), old: full(old), shim: root.0.join("shim.so"), root: root.0.clone() };
    let source = root.0.join("shim.c");
    std::fs::write(&source, include_str!("shim.c")).unwrap();
    let cc = Command::new("cc").args(["-shared", "-fPIC", "-O1", "-w", "-o"]).arg(&env.shim).arg(&source).arg("-ldl").status();
    if !cc.is_ok_and(|s| s.success()) {
        stop("the C compiler `cc` is needed for the shim");
    }
    let mark = root.0.join("mark");
    {
        let t = T::new(&env, "preflight");
        t.new_bin(&t.store()).env("MK_MARK", mark.to_str().unwrap()).run(&["scan"]);
    }
    if !mark.exists() {
        stop("LD_PRELOAD doesn't work on the new program, so clocks and crashes can't be simulated");
    }
    watch();
    // What a check itself does wrong is told below, on one line.
    std::panic::set_hook(Box::new(|_| {}));

    let start = Instant::now();
    let next = AtomicUsize::new(0);
    let (send, results) = channel();
    let (mut bugs, mut broken) = (0, 0);
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            let (send, next, checks, env) = (send.clone(), &next, &checks, &env);
            s.spawn(move || {
                while let Some((id, check)) = checks.get(next.fetch_add(1, Ordering::SeqCst)) {
                    let begin = Instant::now();
                    let t = T::new(env, id);
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&t)));
                    let _ = std::fs::remove_dir_all(&t.dir);
                    let _ = send.send((*id, result, begin.elapsed()));
                }
            });
        }
        drop(send);
        for (id, result, time) in results {
            match result {
                Ok(Ok(())) => println!("ok {id}"),
                Ok(Err(why)) => {
                    bugs += 1;
                    println!("BUG {id} {}", why.replace('\n', " "));
                }
                Err(panic) => {
                    broken += 1;
                    let why = panic.downcast_ref::<String>().cloned().or(panic.downcast_ref::<&str>().map(|s| s.to_string()));
                    println!("ERROR {id} the check itself failed: {}", why.unwrap_or_default().replace('\n', " "));
                }
            }
            if std::env::var_os("CHECKS_TIMES").is_some() {
                eprintln!("  {:5.1} s  {id}", time.as_secs_f64());
            }
        }
    });
    println!("{case}: {} checks, {bugs} bugs{}, {} s", checks.len(), if broken > 0 { format!(", {broken} checks broken") } else { String::new() }, start.elapsed().as_secs());
    drop(root);
    if broken > 0 { ExitCode::from(4) } else if bugs > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
