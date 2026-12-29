//! Made from human/contracts/*.toml by scripts/contracts.py, don't edit.
//!
//! There is nothing to run here. It compiles only if the code has the types and calls of the
//! contracts, so a difference stops the build.
#![allow(dead_code, unused_imports, clippy::all)]
#![cfg(not(loom))]

mod store {
    use minikv::disk::Disk;
    use minikv::codec::Op;
    use minikv::store::{Error, Store};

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
        let _: for<'a, 'b> fn(&'a Store<D>, &'b [u8]) -> Option<&'a [u8]> = Store::<D>::get;
        let _: fn(&mut Store<D>, &[u8], &[u8]) -> Result<u64, Error> = Store::<D>::put;
        let _: fn(&mut Store<D>, &[u8]) -> Result<u64, Error> = Store::<D>::delete;
        let _: fn(&mut Store<D>, Vec<Op>) -> Result<u64, Error> = Store::<D>::write;
        let _: fn(&mut Store<D>) -> Result<(), Error> = Store::<D>::sync;
        let _: fn(&mut Store<D>) -> Result<(), Error> = Store::<D>::compact;
        let _: fn(&Store<D>, &[u8], Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> = Store::<D>::scan;
        let _: fn(&Store<D>) -> u64 = Store::<D>::last_seq;
        let _: fn(Store<D>) -> D = Store::<D>::into_disk;
    }
}
