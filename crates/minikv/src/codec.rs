//! Bytes on disk: frames with a checksum, and the records inside them.

pub const MAX_PAYLOAD: usize = 1 << 20;
pub const MAX_KEY: usize = 1024;

const HEADER: usize = 8;
const PUT: u8 = 1;
const DELETE: u8 = 2;
const PUT_UNTIL: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    /// The buffer ends before the frame does.
    Incomplete,
    Corrupt,
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Put { key: Vec<u8>, value: Vec<u8> },
    Delete { key: Vec<u8> },
    /// Like `Put`, until the moment `ends`, in milliseconds since the start of 1970 (S12).
    PutUntil { key: Vec<u8>, value: Vec<u8>, ends: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub seq: u64,
    pub ops: Vec<Op>,
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// CRC-32/ISO-HDLC, as in zip and PNG.
pub fn crc32(data: &[u8]) -> u32 {
    !crc_update(!0, data)
}

fn crc_update(crc: u32, data: &[u8]) -> u32 {
    data.iter().fold(crc, |crc, byte| CRC_TABLE[((crc ^ *byte as u32) & 0xFF) as usize] ^ (crc >> 8))
}

/// The length is covered too, so a damaged one can't pass for a shorter valid frame (C4).
// rule: C4 v1
fn frame_crc(len: [u8; 4], payload: &[u8]) -> u32 {
    !crc_update(crc_update(!0, &len), payload)
}

// rule: C1 v1, C6 v1
pub fn encode_frame(payload: &[u8]) -> Result<Vec<u8>, CodecError> {
    if payload.len() > MAX_PAYLOAD {
        return Err(CodecError::TooLarge);
    }
    let len = (payload.len() as u32).to_le_bytes();
    let mut out = Vec::with_capacity(HEADER + payload.len());
    out.extend(len);
    let crc = frame_crc(len, payload);
    out.extend(crc.to_le_bytes());
    out.extend(payload);
    // To be sure: read it back before anybody relies on it.
    match decode_frame(&out) {
        Ok((back, _)) if back == payload => Ok(out),
        _ => Err(CodecError::Corrupt),
    }
}

/// The payload of the first frame in `buf`, and the number of bytes the frame takes.
// rule: C1 v1, C3 v1, C4 v1
pub fn decode_frame(buf: &[u8]) -> Result<(&[u8], usize), CodecError> {
    let mut rest = buf;
    let len_bytes: [u8; 4] = take_array(&mut rest).ok_or(CodecError::Incomplete)?;
    let len = u32::from_le_bytes(len_bytes) as usize;
    // Before asking for more bytes: no buffer could ever complete this frame (C4).
    if len > MAX_PAYLOAD {
        return Err(CodecError::Corrupt);
    }
    let crc = take_array(&mut rest).map(u32::from_le_bytes).ok_or(CodecError::Incomplete)?;
    let payload = take(&mut rest, len).ok_or(CodecError::Incomplete)?;
    if frame_crc(len_bytes, payload) != crc {
        return Err(CodecError::Corrupt);
    }
    Ok((payload, HEADER + len))
}

/// The payload for a frame, without the frame.
// rule: C1 v1, C6 v1
pub fn encode_record(rec: &Record) -> Result<Vec<u8>, CodecError> {
    let mut out = rec.seq.to_le_bytes().to_vec();
    out.extend((rec.ops.len() as u32).to_le_bytes());
    for op in &rec.ops {
        let (tag, key, value) = match op {
            Op::Put { key, value } => (PUT, key, Some(value)),
            Op::Delete { key } => (DELETE, key, None),
            Op::PutUntil { key, value, .. } => (PUT_UNTIL, key, Some(value)),
        };
        if !valid_key(key) {
            return Err(CodecError::TooLarge);
        }
        // One step instead of many small ones. The 15 bytes are the tag, the lengths and the end.
        out.reserve(15 + key.len() + value.map_or(0, |value| value.len().min(MAX_PAYLOAD)));
        out.push(tag);
        out.extend((key.len() as u16).to_le_bytes());
        out.extend(key);
        if let Some(value) = value {
            // Before the copy and the cast, so that a huge value costs nothing (C6).
            if value.len() > MAX_PAYLOAD {
                return Err(CodecError::TooLarge);
            }
            out.extend((value.len() as u32).to_le_bytes());
            out.extend(value);
        }
        if let Op::PutUntil { ends, .. } = op {
            out.extend(ends.to_le_bytes());
        }
        if out.len() > MAX_PAYLOAD {
            return Err(CodecError::TooLarge);
        }
    }
    Ok(out)
}

// rule: C5 v1
pub fn decode_record(payload: &[u8]) -> Result<Record, CodecError> {
    // `encode_record` never makes a longer one, so it isn't a valid form (C5).
    if payload.len() > MAX_PAYLOAD {
        return Err(CodecError::Corrupt);
    }
    parse_record(payload).ok_or(CodecError::Corrupt)
}

// rule: C2 v1, C5 v1
fn parse_record(mut rest: &[u8]) -> Option<Record> {
    let seq = u64::from_le_bytes(take_array(&mut rest)?);
    let count = u32::from_le_bytes(take_array(&mut rest)?);
    // No `with_capacity(count)`: the count is only a claim until the bytes are there (C2).
    let mut ops = Vec::new();
    for _ in 0..count {
        ops.push(take_op(&mut rest)?);
    }
    rest.is_empty().then_some(Record { seq, ops })
}

// rule: C5 v1
fn take_op(rest: &mut &[u8]) -> Option<Op> {
    let [tag] = take_array(rest)?;
    let key_len = u16::from_le_bytes(take_array(rest)?);
    let key = take(rest, key_len as usize).filter(|key| valid_key(key))?.to_vec();
    match tag {
        PUT => Some(Op::Put { key, value: take_value(rest)? }),
        DELETE => Some(Op::Delete { key }),
        PUT_UNTIL => {
            let value = take_value(rest)?;
            Some(Op::PutUntil { key, value, ends: u64::from_le_bytes(take_array(rest)?) })
        }
        _ => None,
    }
}

fn take_value(rest: &mut &[u8]) -> Option<Vec<u8>> {
    let len = u32::from_le_bytes(take_array(rest)?);
    Some(take(rest, len as usize)?.to_vec())
}

fn valid_key(key: &[u8]) -> bool {
    (1..=MAX_KEY).contains(&key.len())
}

// rule: C2 v1
fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (head, tail) = rest.split_at_checked(n)?;
    *rest = tail;
    Some(head)
}

fn take_array<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = rest.split_first_chunk()?;
    *rest = tail;
    Some(*head)
}
