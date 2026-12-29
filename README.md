# minikv

A small key-value store in Rust. It keeps its data after a crash, notices damaged files, and can copy itself to other machines.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir get milk

A key can go away by itself. This one is there for half an hour, and then it is as if it had never been:

    cargo run -p minikv -- mydir put session anna ttl 1800

- `load` takes the same line. If the last word but one is `ttl`, the last has to be a whole number of seconds above 0.
- A later `put` of the same key replaces the time too. Without `ttl` the key stays.
- The end is a moment on the machine's clock, so it moves if someone changes that clock.
- The value is in the files until the next `compact`.
- A version from before `ttl` can't open a store that has such a key in its files.
- The lines that a running node takes have no `ttl` yet: there it is a part of the value.

- `crates/minikv`: the program. The files of a store are `wal`, `wal.synced` and `snapshot`.
- `crates/testkit`: disks and networks that fail on purpose, for the tests.
- `crates/reference`: a slow and simple store that the tests compare the real one with.

`cargo test --workspace` runs everything.
