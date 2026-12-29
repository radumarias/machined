//! Writes `tla/TraceData.tla` from simulated runs. `trace [first-seed] [how-many] [events]`

fn main() {
    let number = |i: usize, default: u64| std::env::args().nth(i).map_or(default, |s| s.parse().expect("a number"));
    let (first, count, events) = (number(1, 0), number(2, 20), number(3, 150));
    let mut traces = Vec::new();
    for seed in first..first + count {
        match testkit::cluster::run(seed, events as usize, true, true) {
            Ok((_, trace)) => traces.push((seed, trace.unwrap())),
            Err(why) => {
                // The model is meant to judge the steps, but this one already broke a rule.
                eprintln!("the simulation itself failed: {why}");
                std::process::exit(1);
            }
        }
    }
    let total: usize = traces.iter().map(|(_, t)| t.len()).sum();
    std::fs::write("tla/TraceData.tla", testkit::tla::module(&traces)).expect("run this from the top of the repo");
    println!("wrote {count} traces with {total} events to tla/TraceData.tla");
}
