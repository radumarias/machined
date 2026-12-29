//! What a store must hold, and today's file format, to make big or odd stores with.

use crate::harness::Files;
use std::collections::BTreeMap;

pub type Map = BTreeMap<Vec<u8>, Vec<u8>>;

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Put(Vec<u8>, Vec<u8>),
    Ttl(Vec<u8>, Vec<u8>, u64),
    Del(Vec<u8>),
    Compact,
}

pub fn put(k: &str, v: &str) -> Op {
    Op::Put(k.into(), v.into())
}
pub fn ttl(k: &str, v: &str, s: u64) -> Op {
    Op::Ttl(k.into(), v.into(), s)
}
pub fn del(k: &str) -> Op {
    Op::Del(k.into())
}

/// The pairs after these changes. `expired`: every ttl is over.
pub fn state(ops: &[Op], expired: bool) -> Map {
    let mut map = Map::new();
    for op in ops {
        match op {
            Op::Ttl(k, _, _) if expired => drop(map.remove(k)),
            Op::Put(k, v) | Op::Ttl(k, v, _) => drop(map.insert(k.clone(), v.clone())),
            Op::Del(k) => drop(map.remove(k)),
            Op::Compact => {}
        }
    }
    map
}

/// The lines for `load`.
pub fn lines(ops: &[Op]) -> Vec<u8> {
    let mut out = vec![];
    for op in ops {
        match op {
            Op::Put(k, v) => out.extend([b"put ", &k[..], b" ", v].concat()),
            Op::Ttl(k, v, s) => out.extend([b"put ", &k[..], b" ", v, b" ttl ", s.to_string().as_bytes()].concat()),
            Op::Del(k) => out.extend([b"del ", &k[..]].concat()),
            Op::Compact => out.extend(b"compact"),
        }
        out.push(b'\n');
    }
    out
}

/// What `scan` prints.
pub fn scan(map: &Map) -> Vec<u8> {
    map.iter().flat_map(|(k, v)| [&k[..], b"\t", v, b"\n"].concat()).collect()
}

fn crc32(data: impl Iterator<Item = u8>) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|i| (0..8).fold(i as u32, |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }))
    });
    !data.fold(!0, |c, b| table[((c ^ b as u32) & 255) as usize] ^ (c >> 8))
}

pub fn frame(payload: &[u8]) -> Vec<u8> {
    let len = (payload.len() as u32).to_le_bytes();
    let crc = crc32(len.iter().chain(payload).copied()).to_le_bytes();
    [&len[..], &crc, payload].concat()
}

/// One write, as today's log holds it.
pub fn record(seq: u64, op: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut p = seq.to_le_bytes().to_vec();
    p.extend((op.is_some() as u32).to_le_bytes());
    if let Some((k, v)) = op {
        p.push(1);
        p.extend((k.len() as u16).to_le_bytes());
        p.extend(k);
        p.extend((v.len() as u32).to_le_bytes());
        p.extend(v);
    }
    frame(&p)
}

fn synced(seq: u64, start: u64) -> Vec<u8> {
    frame(&[seq.to_le_bytes(), start.to_le_bytes()].concat())
}

/// A store as the old program leaves it: `kept` pairs in the snapshot, then `logged` writes in the log.
pub fn big_store(kept: u64, logged: u64, pair: impl Fn(u64) -> (Vec<u8>, Vec<u8>)) -> Files {
    let mut files = Files::new();
    if kept > 0 {
        let mut pairs: Vec<_> = (1..=kept).map(&pair).collect();
        pairs.sort();
        let mut snapshot: Vec<u8> = pairs.iter().flat_map(|(k, v)| record(kept, Some((k, v)))).collect();
        snapshot.extend(record(kept, None));
        files.insert("snapshot".into(), snapshot);
    }
    let log = (kept + 1..=kept + logged).flat_map(|n| {
        let (k, v) = pair(n);
        record(n, Some((&k, &v)))
    });
    files.insert("wal".into(), log.collect());
    files.insert("wal.synced".into(), synced(kept + logged, kept));
    files
}

/// xorshift, so that every run does the same.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 >> 11
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    pub fn pick<'a, X>(&mut self, of: &'a [X]) -> &'a X {
        &of[self.below(of.len())]
    }
}
