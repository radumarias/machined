# minikv

A small key-value store in Rust. It keeps its data after a crash, notices damaged files, and can copy itself to other machines.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir get milk

If a file of the store is damaged, every command says so and stops. Then this helps:

    cargo run -p minikv -- mydir repair

It keeps every write up to the first one that can't be read, and prints `ok` and the number of the last write it kept. After that the store works again. The files as they were stay in the folder as `wal.before-repair-1` and so on, and minikv never deletes those. A store that is fine is left as it is.

A `snapshot` holds the result of many writes. If it is damaged, none of them counts as readable, and the store usually starts again from nothing: `ok 0`. For a node, `repair` looks after its store but not after its `raft` files.

- `crates/minikv`: the program. The files of a store are `wal`, `wal.synced` and `snapshot`.
- `crates/testkit`: disks and networks that fail on purpose, for the tests.
- `crates/reference`: a slow and simple store that the tests compare the real one with.

`cargo test --workspace` runs everything.
