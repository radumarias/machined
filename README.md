# minikv

A small key-value store in Rust. It keeps its data after a crash, notices damaged files, and can copy itself to other machines.

    cargo run -p minikv -- mydir put milk 2
    cargo run -p minikv -- mydir get milk
    cargo run -p minikv -- mydir put session anna ttl 1800     # ends by itself after 1800 seconds

The other commands are `del`, `scan`, `count`, `load`, `compact`, `repair`, `backup` and `node`. Run `minikv` without arguments to see them all.

## A copy on another disk

    cargo run -p minikv -- mydir backup /mnt/usb/monday     # prints `ok 10` after ten writes
    cargo run -p minikv -- /mnt/usb/monday get milk

The copy is a store of its own. It has what `mydir` has at that moment, and its number of the last write. A key with a time ends in both at the same moment.

- `/mnt/usb/monday` must be new, and `/mnt/usb` must be there. An empty folder with that name is refused too.
- The folder gets its name only when the copy is whole and safely on the disk. If you see it, the copy is good.
- A backup that is killed or loses power can leave a folder `monday.unfinished-1`. It is no copy, and you can delete it if no backup is running. Later backups leave it alone.
- `mydir` can't be in use by another process, so stop a node before you copy its store. The copy is a plain store and belongs to no node.

## The code

- `crates/minikv`: the program. The files of a store are `wal`, `wal.synced` and `snapshot`.
- `crates/testkit`: disks and networks that fail on purpose, for the tests.
- `crates/reference`: a slow and simple store that the tests compare the real one with.

`cargo test --workspace` runs everything.
