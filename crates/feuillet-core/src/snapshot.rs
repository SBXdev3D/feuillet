//! Undo snapshots that share their unchanged parts.
//!
//! Undo keeps the whole document as it was before each edit, which is always
//! correct whatever the edit did. Two saves of a document a small edit apart
//! are mostly the same bytes, shifted by whatever the edit added or removed.
//! So each snapshot is cut into chunks where the content itself says so (a
//! rolling hash, as in backup tools), and chunks already held by another
//! snapshot are shared instead of copied. Thirty undo steps on a 150 MB file
//! then cost about 150 MB plus what the edits changed, not 4.5 GB.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Weak};

/// Chunks are cut where the rolling hash's low bits are zero: one in 64 KiB
/// on average, never shorter than 16 KiB or longer than 256 KiB.
const MIN_CHUNK: usize = 16 * 1024;
const MAX_CHUNK: usize = 256 * 1024;
const MASK: u64 = (1 << 16) - 1;

/// A document's bytes as shared chunks.
pub(crate) struct Snapshot {
    chunks: Vec<Arc<[u8]>>,
    len: usize,
}

impl Snapshot {
    /// The bytes, put back together.
    pub(crate) fn to_vec(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.len);
        for c in &self.chunks {
            out.extend_from_slice(c);
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.len
    }
}

/// Hands out chunks so equal ones are stored once, for as long as any
/// snapshot still holds them.
#[derive(Default)]
pub(crate) struct ChunkStore {
    /// Chunks by (rolling hash where the chunk ends, length). The hash only
    /// covers the chunk's last 64 bytes, which is enough to tell most chunks
    /// apart; chunks with equal keys are compared byte for byte, so two
    /// different chunks are never mixed up.
    by_key: HashMap<(u64, usize), Vec<Weak<[u8]>>>,
    /// The chunks of the last snapshot, in order. A new snapshot usually
    /// starts with the same bytes, which a plain comparison finds much faster
    /// than the rolling hash.
    last: Vec<Weak<[u8]>>,
}

impl ChunkStore {
    pub(crate) fn snapshot(&mut self, data: &[u8]) -> Snapshot {
        self.by_key.retain(|_, list| {
            list.retain(|w| w.strong_count() > 0);
            !list.is_empty()
        });
        let mut chunks: Vec<Arc<[u8]>> = Vec::new();
        let mut at = 0;
        for chunk in self.last.iter().map_while(Weak::upgrade) {
            if !data[at..].starts_with(&chunk) {
                break;
            }
            at += chunk.len();
            chunks.push(chunk);
        }
        // Cut points depend only on the bytes since the last cut, so starting
        // again at a shared chunk's end finds the same ones.
        for (chunk, key) in cut(&data[at..]) {
            chunks.push(self.intern(chunk, key));
        }
        self.last = chunks.iter().map(Arc::downgrade).collect();
        Snapshot { chunks, len: data.len() }
    }

    fn intern(&mut self, chunk: &[u8], key: u64) -> Arc<[u8]> {
        let list = self.by_key.entry((key, chunk.len())).or_default();
        if let Some(same) = list.iter().filter_map(Weak::upgrade).find(|c| **c == *chunk) {
            return same;
        }
        let new: Arc<[u8]> = Arc::from(chunk);
        list.push(Arc::downgrade(&new));
        new
    }

    /// Bytes held by live snapshots, each shared chunk counted once.
    pub(crate) fn held_bytes(&self) -> usize {
        self.by_key
            .iter()
            .map(|((_, len), list)| len * list.iter().filter(|w| w.strong_count() > 0).count())
            .sum()
    }
}

/// Splits `data` at content-defined points. Each chunk comes with the
/// rolling hash at its end.
fn cut(data: &[u8]) -> impl Iterator<Item = (&[u8], u64)> {
    let gear = gear();
    let mut rest = data;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let limit = rest.len().min(MAX_CHUNK);
        // The hash depends only on the last 64 bytes, so it can start there.
        let start = MIN_CHUNK.min(limit).saturating_sub(64);
        let mut end = limit;
        let mut h: u64 = 0;
        for (i, &b) in rest[..limit].iter().enumerate().skip(start) {
            h = (h << 1).wrapping_add(gear[b as usize]);
            if i >= MIN_CHUNK && h & MASK == 0 {
                end = i + 1;
                break;
            }
        }
        let (chunk, tail) = rest.split_at(end);
        rest = tail;
        Some((chunk, h))
    })
}

/// 256 fixed pseudo-random numbers for the rolling hash.
fn gear() -> &'static [u64; 256] {
    static GEAR: OnceLock<[u64; 256]> = OnceLock::new();
    GEAR.get_or_init(|| {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        std::array::from_fn(|_| {
            // splitmix64
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut x = seed;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x as u8
            })
            .collect()
    }

    #[test]
    fn snapshots_round_trip() {
        let mut store = ChunkStore::default();
        for data in [vec![], vec![7u8; 10], noise(MIN_CHUNK + 1, 1), noise(3 * MAX_CHUNK + 5, 2)] {
            let snap = store.snapshot(&data);
            assert_eq!(snap.len(), data.len());
            assert_eq!(snap.to_vec(), data);
        }
    }

    #[test]
    fn small_edits_share_almost_everything() {
        let mut store = ChunkStore::default();
        let a = noise(20 << 20, 3);
        // An insertion in the middle shifts everything after it.
        let mut b = a.clone();
        b.splice(7_000_000..7_000_000, noise(500, 4));
        b[15_000_000] ^= 0xFF;
        let (sa, sb) = (store.snapshot(&a), store.snapshot(&b));
        assert_eq!(sb.to_vec(), b);
        let held = store.held_bytes();
        assert!(held < a.len() + 2 * MAX_CHUNK, "held {held} for {}", a.len());

        // Dropping a snapshot frees what only it held.
        drop(sa);
        let _ = store.snapshot(&[]);
        assert!(store.held_bytes() <= b.len());
        drop(sb);
        let _ = store.snapshot(&[]);
        assert_eq!(store.held_bytes(), 0);
    }
}
