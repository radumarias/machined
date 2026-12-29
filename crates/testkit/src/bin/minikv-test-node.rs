//! A node with made-up flags that do nothing, to test the switches while `minikv` has no flag.
//! `minikv-test-node <dir> <id> <addr>,<addr>,... <name>,<name>,...`
//!
//! The rest is what `minikv <dir> node <id> <addr>,<addr>,...` runs, but the folder isn't locked, and
//! one that holds a plain store isn't refused. It is in this package so that it is never shipped.

use minikv::flags::Flags;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, id, addrs, names] = &args[..] else {
        eprintln!("usage: minikv-test-node <dir> <id> <addr>,<addr>,... <name>,<name>,...");
        std::process::exit(2);
    };
    let addrs: Vec<String> = addrs.split(',').map(String::from).collect();
    let names: Vec<&'static str> = names.split(',').map(|name| &*String::from(name).leak()).collect();
    let Err(e) = minikv::node::run(dir.as_ref(), id.parse().expect("a number"), &addrs, Flags::made_up(&names));
    eprintln!("minikv-test-node: {e}");
    std::process::exit(3);
}
