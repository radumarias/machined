//! The reference: the "old code" that the rewrite is compared with.
//!
//! It is written to be obviously right and is allowed to be slow. It keeps every write
//! ever made and answers a read by replaying them, so "the state after the first `p`
//! writes" is a question it can always answer. That is what crash tests need.
//!
//! It shares no code and no types with `minikv`, so the two cannot share a mistake.

pub const MAX_PAYLOAD: usize = 1 << 20;
pub const MAX_KEY: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Put(Vec<u8>, Vec<u8>),
    /// Gone from this moment on, in milliseconds since 1970.
    PutUntil(Vec<u8>, Vec<u8>, u64),
    Delete(Vec<u8>),
}

#[derive(Debug, Clone, Default)]
pub struct Store {
    history: Vec<Vec<Op>>,
    /// The moment that every question is asked at. Time passes only when a test says so.
    pub now: u64,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// Accepts a batch, or returns `None` and changes nothing.
    pub fn write(&mut self, ops: Vec<Op>) -> Option<u64> {
        let valid = !ops.is_empty()
            && ops.iter().all(|op| {
                let key = match op {
                    Op::Put(k, _) | Op::PutUntil(k, _, _) | Op::Delete(k) => k,
                };
                !key.is_empty() && key.len() <= MAX_KEY
            })
            && encode_record(self.last_seq() + 1, &ops).len() <= MAX_PAYLOAD;
        if !valid {
            return None;
        }
        self.history.push(ops);
        Some(self.last_seq())
    }

    pub fn last_seq(&self) -> u64 {
        self.history.len() as u64
    }

    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        self.state_at(self.last_seq())
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    pub fn scan(&self, from: &[u8], to: Option<&[u8]>) -> Vec<(Vec<u8>, Vec<u8>)> {
        self.state_at(self.last_seq())
            .into_iter()
            .filter(|(k, _)| k.as_slice() >= from && to.is_none_or(|t| k.as_slice() < t))
            .collect()
    }

    /// The sorted contents after the first `p` writes, as they are now.
    pub fn state_at(&self, p: u64) -> Vec<(Vec<u8>, Vec<u8>)> {
        let mut pairs: Vec<(Vec<u8>, Vec<u8>, Option<u64>)> = Vec::new();
        for op in self.history[..p as usize].iter().flatten() {
            match op {
                Op::Put(k, v) => {
                    pairs.retain(|(pk, _, _)| pk != k);
                    pairs.push((k.clone(), v.clone(), None));
                }
                Op::PutUntil(k, v, until) => {
                    pairs.retain(|(pk, _, _)| pk != k);
                    pairs.push((k.clone(), v.clone(), Some(*until)));
                }
                Op::Delete(k) => pairs.retain(|(pk, _, _)| pk != k),
            }
        }
        // Only at the end: a put that has ended still replaced what was there before it.
        pairs.retain(|(_, _, until)| until.is_none_or(|until| self.now < until));
        pairs.sort();
        pairs.into_iter().map(|(k, v, _)| (k, v)).collect()
    }

    /// Forgets every write after the first `p`, which is what a crash does.
    pub fn crash_to(&mut self, p: u64) {
        self.history.truncate(p as usize);
    }
}

/// CRC-32/ISO-HDLC one bit at a time, straight from the definition.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

pub fn encode_frame(payload: &[u8]) -> Vec<u8> {
    let len = (payload.len() as u32).to_le_bytes();
    let mut checked = len.to_vec();
    checked.extend(payload);
    let mut out = len.to_vec();
    out.extend(crc32(&checked).to_le_bytes());
    out.extend(payload);
    out
}

pub fn encode_record(seq: u64, ops: &[Op]) -> Vec<u8> {
    let mut out = seq.to_le_bytes().to_vec();
    out.extend((ops.len() as u32).to_le_bytes());
    for op in ops {
        match op {
            Op::Put(k, v) => {
                out.push(1);
                out.extend((k.len() as u16).to_le_bytes());
                out.extend(k);
                out.extend((v.len() as u32).to_le_bytes());
                out.extend(v);
            }
            Op::PutUntil(k, v, until) => {
                out.push(3);
                out.extend((k.len() as u16).to_le_bytes());
                out.extend(k);
                out.extend((v.len() as u32).to_le_bytes());
                out.extend(v);
                out.extend(until.to_le_bytes());
            }
            Op::Delete(k) => {
                out.push(2);
                out.extend((k.len() as u16).to_le_bytes());
                out.extend(k);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_published_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn answers_from_history() {
        let mut s = Store::new();
        assert_eq!(s.write(vec![Op::Put(b"a".to_vec(), b"1".to_vec())]), Some(1));
        assert_eq!(s.write(vec![Op::Put(b"a".to_vec(), b"2".to_vec())]), Some(2));
        assert_eq!(s.write(vec![Op::Delete(b"a".to_vec())]), Some(3));
        assert_eq!(s.get(b"a"), None);
        assert_eq!(s.state_at(1), vec![(b"a".to_vec(), b"1".to_vec())]);
        assert_eq!(s.write(vec![]), None);
        s.crash_to(2);
        assert_eq!(s.get(b"a"), Some(b"2".to_vec()));
        s.write(vec![Op::PutUntil(b"a".to_vec(), b"3".to_vec(), 10)]);
        s.now = 9;
        assert_eq!(s.get(b"a"), Some(b"3".to_vec()));
        s.now = 10;
        assert_eq!(s.get(b"a"), None);
    }
}
