# minikv

A small key-value store in Rust. It keeps its data after a crash, notices damaged files, and can copy itself to other machines.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir get milk
    cargo run -p minikv -- mydir put session anna ttl 1800     # ends by itself after 1800 seconds

The other commands are `del`, `scan`, `count`, `load`, `compact`, `repair`, `backup` and `node`. Run `minikv` without arguments to see them all.

- `crates/minikv`: the program. The files of a store are `wal`, `wal.synced` and `snapshot`.
- `crates/testkit`: disks and networks that fail on purpose, for the tests.
- `crates/reference`: a slow and simple store that the tests compare the real one with.

`cargo test --workspace` runs everything.

`fuzz/` has programs that try random input. They run on GitHub for each pull request: `cargo +nightly fuzz run decode`, `open` and `ops`.
