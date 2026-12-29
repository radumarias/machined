use std::{io, marker::PhantomData};
pub trait LogSink { fn append(&mut self, data: &[u8]) -> io::Result<()>; fn sync(&mut self) -> io::Result<()>; }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupError;
pub struct GroupCommit<S>(PhantomData<S>);
impl<S: LogSink> GroupCommit<S> {
    pub fn new(_: S) -> Self { todo!() }
    pub fn commit(&self, _: Vec<u8>) -> Result<(), GroupError> { todo!() }
    pub fn into_sink(self) -> S { todo!() }
}
