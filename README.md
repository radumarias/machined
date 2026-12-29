# minikv

A small key-value store in Rust. It keeps its data after a crash, notices damaged files, and can copy itself to other machines.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir get milk
    cargo run -p minikv -- mydir put session anna ttl 1800     # ends by itself after 1800 seconds

The other commands are `del`, `scan`, `count`, `load`, `compact`, `repair`, `backup` and `node`. Run `minikv` without arguments to see them all.

## Backup

    cargo run -p minikv -- mydir backup /mnt/usb/monday

This makes `/mnt/usb/monday`, a store of its own with what is in `mydir` now, and prints `ok` with the number of the last write in it.

- `monday` has to be a new name, in a folder that is there and is not inside a store. Stop a `load` or a node that is running on `mydir` first.
- If you see `monday`, it is the whole copy. Until then it is called `monday.unfinished-1`, and no command takes it. After a power cut or a `kill` such a folder can stay. It is in nobody's way, and you can delete it.
- A key with a time ends in the copy when it ends in `mydir`.
- The copy of a node's folder is an ordinary store, and can't be started as a node. It has the writes that this node knows of. If the node was stopped before its store had all of them, `backup` says so and makes no copy: start the node, let it catch up, and stop it again.

## The parts

- `crates/minikv`: the program. The files of a store are `wal`, `wal.synced` and `snapshot`.
- `crates/testkit`: disks and networks that fail on purpose, for the tests.
- `crates/reference`: a slow and simple store that the tests compare the real one with.

`cargo test --workspace` runs everything.
