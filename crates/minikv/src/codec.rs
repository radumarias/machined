pub const MAX_PAYLOAD: usize = 1 << 20;
pub const MAX_KEY: usize = 1024;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError { Incomplete, Corrupt, TooLarge }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op { Put { key: Vec<u8>, value: Vec<u8> }, Delete { key: Vec<u8> } }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record { pub seq: u64, pub ops: Vec<Op> }
pub fn crc32(_: &[u8]) -> u32 { todo!() }
pub fn encode_frame(_: &[u8]) -> Result<Vec<u8>, CodecError> { todo!() }
pub fn decode_frame(_: &[u8]) -> Result<(&[u8], usize), CodecError> { todo!() }
pub fn encode_record(_: &Record) -> Result<Vec<u8>, CodecError> { todo!() }
pub fn decode_record(_: &[u8]) -> Result<Record, CodecError> { todo!() }
