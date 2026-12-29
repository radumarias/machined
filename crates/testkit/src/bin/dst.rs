//! Deterministic simulation. `dst store|cluster [first-seed] [how-many]`
//!
//! Prints the first seed that breaks a rule and exits with 1. Run it again with that
//! seed and a count of 1 to replay the same life.

use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let what = args.first().map_or("", String::as_str);
    let number = |i: usize, default: u64| args.get(i).map_or(default, |s| s.parse().expect("a number"));
    let (first, count) = (number(1, 0), number(2, 2000));
    let start = Instant::now();
    let (mut a, mut b, mut c) = (0u64, 0u64, 0u64);
    for seed in first..first + count {
        let result = match what {
            "store" => testkit::store_sim::run(seed).map(|s| (s.writes, s.crashes, s.compactions)),
            "cluster" => testkit::cluster::run(seed, 400, false, false).map(|(s, _)| (s.committed as u64, s.crashes as u64, s.elections_won as u64)),
            _ => {
                eprintln!("usage: dst store|cluster [first-seed] [how-many]");
                std::process::exit(2);
            }
        };
        match result {
            Ok((x, y, z)) => (a, b, c) = (a + x, b + y, c + z),
            Err(why) => {
                println!("FAILED after {} seeds in {:.2?}: {why}", seed - first + 1, start.elapsed());
                println!("replay: cargo run --release -p testkit --bin dst -- {what} {seed} 1");
                std::process::exit(1);
            }
        }
    }
    let names = if what == "store" { ["writes", "crashes", "compactions"] } else { ["commits", "crashes", "elections won"] };
    println!("ok: {count} seeds in {:.2?}, {a} {}, {b} {}, {c} {}", start.elapsed(), names[0], names[1], names[2]);
}
