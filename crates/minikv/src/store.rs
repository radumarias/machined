use crate::{codec::Op, disk::Disk};
use std::marker::PhantomData;
#[derive(Debug)]
pub enum Error { Invalid(&'static str), Corrupt(String), Io(std::io::Error), Poisoned }
impl std::fmt::Display for Error { fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { todo!() } }
impl std::error::Error for Error {}
#[derive(Debug)]
pub struct Store<D>(PhantomData<D>);
impl<D: Disk> Store<D> {
    pub fn open(_: D) -> Result<Self, Error> { todo!() }
    pub fn get(&self, _: &[u8]) -> Option<&[u8]> { todo!() }
    pub fn put(&mut self, _: &[u8], _: &[u8]) -> Result<u64, Error> { todo!() }
    pub fn delete(&mut self, _: &[u8]) -> Result<u64, Error> { todo!() }
    pub fn write(&mut self, _: Vec<Op>) -> Result<u64, Error> { todo!() }
    pub fn sync(&mut self) -> Result<(), Error> { todo!() }
    pub fn compact(&mut self) -> Result<(), Error> { todo!() }
    pub fn scan(&self, _: &[u8], _: Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> { todo!() }
    pub fn last_seq(&self) -> u64 { todo!() }
    pub fn into_disk(self) -> D { todo!() }
}
