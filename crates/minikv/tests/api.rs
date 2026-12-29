//! Made from human/contracts/*.toml by scripts/contracts.py, don't edit.
//!
//! There is nothing to run here. It compiles only if the code has the types and calls of the
//! contracts, so a difference stops the build.
#![allow(dead_code, unused_imports, clippy::all)]
#![cfg(not(loom))]

mod codec {
    use minikv::disk::Disk;
    use minikv::codec::*;

    const _: () = assert!(MAX_PAYLOAD == 1_048_576);
    const _: () = assert!(MAX_KEY == 1_024);
    fn _record_can() {
        fn needs<T: std::fmt::Debug + Clone + PartialEq + Eq>() {}
        needs::<Record>();
    }
    fn _record_is(x: Record) {
        let Record { seq, ops } = x;
        let _: u64 = seq;
        let _: Vec<Op> = ops;
    }
    fn _op_can() {
        fn needs<T: std::fmt::Debug + Clone + PartialEq + Eq>() {}
        needs::<Op>();
    }
    fn _op_is_one_of(x: Op) {
        match x {
            Op::Put { key, value } => { let _: Vec<u8> = key; let _: Vec<u8> = value; }
            Op::Delete { key } => { let _: Vec<u8> = key; }
            Op::PutUntil { key, value, ends } => { let _: Vec<u8> = key; let _: Vec<u8> = value; let _: u64 = ends; }
        }
    }
    fn _codecerror_can() {
        fn needs<T: std::fmt::Debug + Clone + Copy + PartialEq + Eq>() {}
        needs::<CodecError>();
    }
    fn _codecerror_is_one_of(x: CodecError) {
        match x {
            CodecError::Incomplete => {}
            CodecError::Corrupt => {}
            CodecError::TooLarge => {}
        }
    }
    fn _calls() {
        let _: fn(&[u8]) -> u32 = crc32;
        let _: fn(&[u8]) -> Result<Vec<u8>, CodecError> = encode_frame;
        let _: for<'a> fn(&'a [u8]) -> Result<(&'a [u8], usize), CodecError> = decode_frame;
        let _: fn(&Record) -> Result<Vec<u8>, CodecError> = encode_record;
        let _: fn(&[u8]) -> Result<Record, CodecError> = decode_record;
    }
}

mod disk {
    use minikv::disk::Disk;
    use minikv::disk::FsDisk;
    use std::io;
    use std::path::PathBuf;

    fn _fsdisk_can() {
        fn needs<T: Disk>() {}
        needs::<FsDisk>();
    }
    fn _disk_calls<T: Disk>() {
        let _: fn(&T, &str) -> io::Result<Option<Vec<u8>>> = T::read;
        let _: fn(&mut T, &str, &[u8]) -> io::Result<()> = T::append;
        let _: fn(&mut T, &str, u64) -> io::Result<()> = T::truncate;
        let _: fn(&mut T, &str) -> io::Result<()> = T::sync;
        let _: fn(&mut T, &str, &str) -> io::Result<()> = T::rename;
        let _: fn(&mut T, &str) -> io::Result<()> = T::remove;
        let _: fn(&mut T) -> io::Result<()> = T::sync_dir;
    }
    fn _fsdisk_calls() {
        let _: fn(PathBuf) -> io::Result<FsDisk> = FsDisk::open;
    }
}

mod flags {
    use minikv::disk::Disk;
    use minikv::flags::{Flag, Flags, Unknown};

    fn _flag_can() {
        fn needs<T: std::fmt::Debug + Copy + PartialEq>() {}
        needs::<Flag>();
    }
    fn _flag_is_one_of(x: Flag) {
        match x {
            Flag::NewSend => {}
        }
    }
    fn _unknown_can() {
        fn needs<T: std::fmt::Debug>() {}
        needs::<Unknown>();
    }
    fn _flags_calls() {
        let _: fn() -> Flags = Flags::new;
        let _: fn(&mut Flags, &str, bool) -> Result<(), Unknown> = Flags::switch;
        let _: fn(&Flags, Flag) -> bool = Flags::is_on;
        let _: fn(&Flags) -> Vec<(&'static str, bool)> = Flags::list;
    }
}

mod group {
    use minikv::disk::Disk;
    use minikv::group::{GroupCommit, GroupError, LogSink};
    use std::io;

    fn _grouperror_can() {
        fn needs<T: std::fmt::Debug + Clone + PartialEq + Eq>() {}
        needs::<GroupError>();
    }
    fn _logsink_calls<T: LogSink>() {
        let _: fn(&mut T, &[u8]) -> io::Result<()> = T::append;
        let _: fn(&mut T) -> io::Result<()> = T::sync;
    }
    fn _groupcommit_calls<S: LogSink>() {
        let _: fn(S) -> GroupCommit<S> = GroupCommit::<S>::new;
        let _: fn(&GroupCommit<S>, Vec<u8>) -> Result<(), GroupError> = GroupCommit::<S>::commit;
        let _: fn(GroupCommit<S>) -> S = GroupCommit::<S>::into_sink;
    }
}

mod raft {
    use minikv::disk::Disk;
    use minikv::raft::*;
    use minikv::store::Error;

    fn _entry_can() {
        fn needs<T: std::fmt::Debug + Clone + PartialEq + Eq>() {}
        needs::<Entry>();
    }
    fn _entry_is(x: Entry) {
        let Entry { term, data } = x;
        let _: u64 = term;
        let _: Vec<u8> = data;
    }
    fn _envelope_can() {
        fn needs<T: std::fmt::Debug + Clone + PartialEq + Eq>() {}
        needs::<Envelope>();
    }
    fn _envelope_is(x: Envelope) {
        let Envelope { from, to, msg } = x;
        let _: u8 = from;
        let _: u8 = to;
        let _: Msg = msg;
    }
    fn _msg_can() {
        fn needs<T: std::fmt::Debug + Clone + PartialEq + Eq>() {}
        needs::<Msg>();
    }
    fn _msg_is_one_of(x: Msg) {
        match x {
            Msg::RequestVote { term, last_index, last_term } => { let _: u64 = term; let _: u64 = last_index; let _: u64 = last_term; }
            Msg::Vote { term, granted } => { let _: u64 = term; let _: bool = granted; }
            Msg::Append { term, prev_index, prev_term, entries, commit } => { let _: u64 = term; let _: u64 = prev_index; let _: u64 = prev_term; let _: Vec<Entry> = entries; let _: u64 = commit; }
            Msg::AppendReply { term, ok, match_index } => { let _: u64 = term; let _: bool = ok; let _: u64 = match_index; }
        }
    }
    fn _role_can() {
        fn needs<T: std::fmt::Debug + Clone + Copy + PartialEq + Eq>() {}
        needs::<Role>();
    }
    fn _role_is_one_of(x: Role) {
        match x {
            Role::Follower => {}
            Role::Candidate => {}
            Role::Leader => {}
        }
    }
    fn _node_calls<D: Disk>() {
        let _: fn(u8, Vec<u8>, D) -> Result<Node<D>, Error> = Node::<D>::open;
        let _: fn(&mut Node<D>) -> Result<Vec<Envelope>, Error> = Node::<D>::campaign;
        let _: fn(&mut Node<D>) -> Result<Vec<Envelope>, Error> = Node::<D>::heartbeat;
        let _: fn(&mut Node<D>, bool) = Node::<D>::send_new_only;
        let _: fn(&mut Node<D>, Vec<u8>) -> Result<(u64, Vec<Envelope>), Error> = Node::<D>::propose;
        let _: fn(&mut Node<D>, Envelope) -> Result<Vec<Envelope>, Error> = Node::<D>::step;
        let _: fn(&Node<D>) -> Role = Node::<D>::role;
        let _: fn(&Node<D>) -> u64 = Node::<D>::term;
        let _: fn(&Node<D>) -> Option<u8> = Node::<D>::voted_for;
        let _: fn(&Node<D>) -> u64 = Node::<D>::commit_index;
        let _: fn(&Node<D>) -> u64 = Node::<D>::last_index;
        let _: for<'a> fn(&'a Node<D>, u64) -> Option<&'a Entry> = Node::<D>::entry;
        let _: fn(Node<D>) -> D = Node::<D>::into_disk;
    }
}

mod store {
    use minikv::disk::Disk;
    use minikv::codec::Op;
    use minikv::store::{Error, SetAside, Store, MAX_TTL};

    const _: () = assert!(MAX_TTL == 1_000_000_000);
    fn _setaside_can() {
        fn needs<T: std::fmt::Debug>() {}
        needs::<SetAside>();
    }
    fn _setaside_is(x: SetAside) {
        let SetAside { number, given_up, perhaps_power_cut } = x;
        let _: u64 = number;
        let _: Option<u64> = given_up;
        let _: bool = perhaps_power_cut;
    }
    fn _error_can() {
        fn needs<T: std::fmt::Debug + std::fmt::Display + std::error::Error>() {}
        needs::<Error>();
    }
    fn _error_is_one_of(x: Error) {
        match x {
            Error::Invalid(x0) => { let _: &'static str = x0; }
            Error::Corrupt(x0) => { let _: String = x0; }
            Error::Io(x0) => { let _: std::io::Error = x0; }
            Error::Poisoned => {}
        }
    }
    fn _store_calls<D: Disk>() {
        let _: fn(D) -> Result<Store<D>, Error> = Store::<D>::open;
        let _: fn(D, Box<dyn Fn() -> u64 + Send>) -> Result<Store<D>, Error> = Store::<D>::open_with_clock;
        let _: fn(D) -> Result<(Store<D>, Option<SetAside>), Error> = Store::<D>::repair;
        let _: for<'a, 'b> fn(&'a Store<D>, &'b [u8]) -> Option<&'a [u8]> = Store::<D>::get;
        let _: fn(&mut Store<D>, &[u8], &[u8]) -> Result<u64, Error> = Store::<D>::put;
        let _: fn(&mut Store<D>, &[u8], &[u8], u64) -> Result<u64, Error> = Store::<D>::put_ttl;
        let _: fn(&mut Store<D>, &[u8]) -> Result<u64, Error> = Store::<D>::delete;
        let _: fn(&mut Store<D>, Vec<Op>) -> Result<u64, Error> = Store::<D>::write;
        let _: fn(&mut Store<D>) -> Result<(), Error> = Store::<D>::sync;
        let _: fn(&mut Store<D>) -> Result<(), Error> = Store::<D>::compact;
        let _: fn(&Store<D>, &[u8], Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> = Store::<D>::scan;
        let _: fn(&Store<D>) -> u64 = Store::<D>::last_seq;
        let _: fn(Store<D>) -> D = Store::<D>::into_disk;
    }
}
