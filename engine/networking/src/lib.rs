//! Small UDP building blocks. No game assumptions. All wire allocations are bounded.
//! Snapshots supersede one another. Ordered messages use cumulative acknowledgement.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    borrow::Cow,
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

pub const MTU: usize = 1180;
const HEADER: usize = 16;
const CHUNK: usize = MTU - HEADER;
pub const MAX_PACKET: usize = CHUNK * 8;
pub const MAGIC: [u8; 4] = *b"TD07";

pub fn pack<T: Serialize>(msg: &T) -> Result<Vec<u8>> {
    let data = postcard::to_stdvec(msg)?;
    ensure!(data.len() <= MAX_PACKET, "Message exceeds budget");
    Ok(data)
}
pub fn unpack<T: DeserializeOwned>(data: &[u8]) -> Result<T> {
    ensure!(data.len() <= MAX_PACKET, "Oversized message");
    let (m, rest) = postcard::take_from_bytes(data)?;
    ensure!(rest.is_empty(), "Trailing data");
    Ok(m)
}
/// No confidentiality or authenticity is inferred from this checksum.
pub fn fingerprint(data: &[u8]) -> u32 {
    data.iter().fold(2166136261, |v, b| {
        (v ^ u32::from(*b)).wrapping_mul(16777619)
    })
}
/// Encode directly in the caller's scratch space. The serialized bytes are
/// identical to pack(), but no heap buffer has to be returned to the caller.
pub fn pack_into<'a, T: Serialize>(value: &T, dst: &'a mut [u8]) -> Result<&'a [u8]> {
    let limit = dst.len().min(MAX_PACKET);
    Ok(postcard::to_slice(value, &mut dst[..limit])?)
}

fn write_header(bytes: &mut [u8], id: u32, len: usize, hash: u32) {
    bytes[..4].copy_from_slice(&MAGIC);
    bytes[4..8].copy_from_slice(&id.to_le_bytes());
    bytes[8..12].copy_from_slice(&hash.to_le_bytes());
    bytes[12..14].copy_from_slice(&(len as u16).to_le_bytes());
    bytes[14] = 0;
    bytes[15] = len.div_ceil(CHUNK) as u8;
}

/// Send path for clients, where the complete message must fit a single UDP
/// payload. Serialize after the header so there is no extra payload copy.
pub fn datagram<'a, T: Serialize>(value: &T, id: u32, dst: &'a mut [u8; MTU]) -> Result<&'a [u8]> {
    let data = pack_into(value, &mut dst[HEADER..]).context("Datagram limit exceeded")?;
    let len = data.len();
    ensure!(len > 0, "Empty packet");
    let hash = fingerprint(data);
    write_header(dst, id, len, hash);
    Ok(&dst[..HEADER + len])
}
pub fn fragment(data: &[u8], id: u32, mut send: impl FnMut(&[u8])) -> Result<()> {
    ensure!(!data.is_empty() && data.len() <= MAX_PACKET, "Packet size");
    let mut bytes = [0u8; MTU];
    write_header(&mut bytes, id, data.len(), fingerprint(data));
    for (index, part) in data.chunks(CHUNK).enumerate() {
        bytes[14] = index as u8;
        bytes[HEADER..HEADER + part.len()].copy_from_slice(part);
        send(&bytes[..HEADER + part.len()]);
    }
    Ok(())
}
#[derive(Default)]
pub struct Assembler {
    slots: VecDeque<Partial>,
}
struct Partial {
    id: u32,
    hash: u32,
    mask: u16,
    bytes: Vec<u8>,
}
impl Assembler {
    /// Single packets borrow the reader's receive buffer. Only fragmented
    /// messages retain data beyond the current call.
    pub fn push<'a>(&mut self, p: &'a [u8], allow_fragment: bool) -> Result<Option<Cow<'a, [u8]>>> {
        ensure!(
            p.len() > HEADER && p.len() <= MTU && p[..4] == MAGIC,
            "Unknown datagram"
        );
        let id = u32::from_le_bytes(p[4..8].try_into()?);
        let hash = u32::from_le_bytes(p[8..12].try_into()?);
        let len = u16::from_le_bytes(p[12..14].try_into()?) as usize;
        let idx = p[14] as usize;
        let total = p[15] as usize;
        ensure!(
            len <= MAX_PACKET && len > 0 && total == len.div_ceil(CHUNK) && idx < total,
            "Invalid fragment header"
        );
        ensure!(
            p.len() - HEADER == (len - idx * CHUNK).min(CHUNK),
            "Truncated datagram"
        );
        if total == 1 {
            ensure!(hash == fingerprint(&p[HEADER..]), "Bad checksum");
            return Ok(Some(Cow::Borrowed(&p[HEADER..])));
        }
        ensure!(allow_fragment, "Client traffic must fit one datagram");
        if !self
            .slots
            .iter()
            .any(|s| s.id == id && s.hash == hash && s.bytes.len() == len)
        {
            if self.slots.len() == 5 {
                self.slots.pop_front();
            }
            self.slots.push_back(Partial {
                id,
                hash,
                mask: 0,
                bytes: vec![0; len],
            })
        }
        let i = self
            .slots
            .iter()
            .position(|s| s.id == id && s.hash == hash && s.bytes.len() == len)
            .unwrap();
        let slot = &mut self.slots[i];
        slot.bytes[idx * CHUNK..idx * CHUNK + p.len() - HEADER].copy_from_slice(&p[HEADER..]);
        slot.mask |= 1 << idx;
        if slot.mask != (1u16 << total) - 1 {
            return Ok(None);
        }
        let result = self.slots.remove(i).unwrap().bytes;
        ensure!(fingerprint(&result) == hash, "Fragment mismatch");
        Ok(Some(Cow::Owned(result)))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reliable<T> {
    pub id: u32,
    pub payload: T,
}
pub struct Channel<T> {
    pending: VecDeque<Reliable<T>>,
    offered: usize,
    tx: u32,
    rx: u32,
}
impl<T> Default for Channel<T> {
    fn default() -> Self {
        Self {
            pending: VecDeque::new(),
            offered: 0,
            tx: 0,
            rx: 0,
        }
    }
}
impl<T> Channel<T> {
    pub fn queue(&mut self, value: T) -> bool {
        if self.pending.len() >= 64 {
            return false;
        }
        self.tx = self.tx.wrapping_add(1);
        self.pending.push_back(Reliable {
            id: self.tx,
            payload: value,
        });
        true
    }
    /// Sliding window, bounded by both wire bytes and message count. Every
    /// unconfirmed prefix can be retransmitted without skipping a sequence.
    pub fn batch(&mut self, count: usize, mut budget: usize) -> Vec<Reliable<T>>
    where
        T: Serialize + Clone,
    {
        let mut batch = Vec::with_capacity(self.pending.len().min(count));
        for item in self.pending.iter().take(count) {
            let Ok(n) = postcard::experimental::serialized_size(item) else {
                break;
            };
            if n > budget {
                break;
            }
            budget -= n;
            batch.push(item.clone());
        }
        self.offered = self.offered.max(batch.len());
        batch
    }
    pub fn accept(&mut self, id: u32) -> bool {
        if id == self.rx.wrapping_add(1) {
            self.rx = id;
            true
        } else {
            false
        }
    }
    pub fn ack(&self) -> u32 {
        self.rx
    }
    pub fn confirm(&mut self, id: u32) {
        if let Some(last) = self
            .pending
            .iter()
            .take(self.offered)
            .position(|n| n.id == id)
        {
            self.pending.drain(..=last);
            self.offered -= last + 1;
        }
    }
    pub fn backlog(&self) -> usize {
        self.pending.len()
    }
}

/// A delta is a run of (unchanged bytes, literal bytes, literal). Never chain
/// against unacknowledged data; missing baselines cause an explicit full refresh.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Delta {
    pub base: u32,
    pub length: u16,
    pub data: Vec<u8>,
}
impl Delta {
    pub fn encode(current: &[u8], base: Option<(u32, &[u8])>) -> Result<Self> {
        Self::encode_reusing(current, base, Vec::new())
    }
    fn encode_reusing(
        current: &[u8],
        base: Option<(u32, &[u8])>,
        mut out: Vec<u8>,
    ) -> Result<Self> {
        ensure!(current.len() <= MAX_PACKET, "Snapshot too large");
        out.clear();
        out.reserve(current.len());
        if let Some((seq, old)) = base.filter(|(id, _)| *id != 0) {
            let eq = |i: usize| i < old.len() && old[i] == current[i];
            let mut cursor = 0;
            while cursor < current.len() {
                let start = cursor;
                while cursor < current.len() && eq(cursor) && cursor - start < 255 {
                    cursor += 1
                }
                let diff = cursor;
                while cursor < current.len() && cursor - diff < 255 {
                    if diff != cursor
                        && cursor + 3 <= current.len()
                        && eq(cursor)
                        && eq(cursor + 1)
                        && eq(cursor + 2)
                    {
                        break;
                    }
                    cursor += 1;
                }
                // A run only increases the stream length. Abort before a
                // losing delta could grow the allocation past the raw size.
                if out.len() + 2 + (cursor - diff) + 4 >= current.len() {
                    out.clear();
                    break;
                }
                out.push((diff - start) as u8);
                out.push((cursor - diff) as u8);
                out.extend_from_slice(&current[diff..cursor]);
            }
            if !out.is_empty() {
                return Ok(Self {
                    base: seq,
                    length: current.len() as u16,
                    data: out,
                });
            }
        }
        out.extend_from_slice(current);
        Ok(Self {
            base: 0,
            length: current.len() as u16,
            data: out,
        })
    }
    pub fn decode(&self, previous: Option<&[u8]>) -> Result<Vec<u8>> {
        let n = self.length as usize;
        ensure!(n <= MAX_PACKET, "Oversized delta");
        if self.base == 0 {
            ensure!(self.data.len() == n, "Truncated snapshot");
            return Ok(self.data.clone());
        }
        let old = previous.context("Missing delta baseline")?;
        let mut result = Vec::with_capacity(n);
        let mut i = 0;
        while i < self.data.len() {
            ensure!(i + 2 <= self.data.len(), "Missing run");
            let skip = self.data[i] as usize;
            let literal = self.data[i + 1] as usize;
            i += 2;
            let cursor = result.len();
            let end = cursor + skip;
            ensure!(
                literal + skip != 0 && end + literal <= n && i + literal <= self.data.len(),
                "Delta bounds"
            );
            if skip > 0 {
                ensure!(end <= old.len(), "Missing baseline range");
                result.extend_from_slice(&old[cursor..end])
            }
            result.extend_from_slice(&self.data[i..i + literal]);
            i += literal;
        }
        ensure!(result.len() == n, "Wrong delta length");
        Ok(result)
    }
}
#[derive(Default)]
pub struct History(VecDeque<(u32, Vec<u8>)>);
impl History {
    fn evict(&mut self) -> Option<Vec<u8>> {
        if self.0.len() >= 64 {
            self.0.pop_front().map(|(_, bytes)| bytes)
        } else {
            None
        }
    }
    pub fn insert(&mut self, seq: u32, bytes: Vec<u8>) {
        self.evict();
        self.0.push_back((seq, bytes))
    }

    /// Serialize in the sender's packet workspace, then save the complete
    /// state for future ACKs. The caller may recycle Delta::data after send.
    /// Read the baseline before eviction: the oldest retained tick may still
    /// be the last one acknowledged by this observer.
    pub fn snapshot<T: Serialize>(
        &mut self,
        tick: u32,
        ack: u32,
        state: &T,
        packet: &mut [u8],
        recycled: Vec<u8>,
    ) -> Result<Delta> {
        let bytes = pack_into(state, packet)?;
        let base = self.get(ack).map(|old| (ack, old));
        let update = Delta::encode_reusing(bytes, base, recycled)?;
        let mut saved = self.evict().unwrap_or_default();
        saved.clear();
        saved.extend_from_slice(bytes);
        self.0.push_back((tick, saved));
        Ok(update)
    }
    pub fn get(&self, seq: u32) -> Option<&[u8]> {
        self.0
            .iter()
            .rev()
            .find(|(s, _)| *s == seq)
            .map(|(_, b)| b.as_slice())
    }
}
pub struct Bucket {
    tokens: f32,
    burst: f32,
    rate: f32,
    last: Instant,
}
impl Bucket {
    pub fn new(rate: f32, burst: f32) -> Self {
        Self {
            tokens: burst,
            burst,
            rate,
            last: Instant::now(),
        }
    }
    pub fn allow(&mut self, now: Instant) -> bool {
        self.allow_advance(now, 0)
    }
    /// Borrow at most `limit` future tokens. The refill rate and the maximum
    /// stored credit never change. Ordinary consumers must wait for repayment.
    pub fn allow_advance(&mut self, now: Instant, limit: u16) -> bool {
        self.tokens = (self.tokens
            + now.saturating_duration_since(self.last).as_secs_f32() * self.rate)
            .min(self.burst);
        self.last = now;
        if self.tokens < 1. - f32::from(limit) {
            false
        } else {
            self.tokens -= 1.;
            true
        }
    }
}
#[test]
fn burst_advance_is_bounded_and_repaid_before_normal_use() {
    let mut rate = Bucket::new(1000., 2.);
    let now = Instant::now();
    assert!(rate.allow(now) && rate.allow(now) && !rate.allow(now));
    for _ in 0..4 {
        assert!(rate.allow_advance(now, 4));
    }
    assert!(!rate.allow_advance(now, 4));
    assert!(!rate.allow(now + std::time::Duration::from_millis(4)));
    let end = now + std::time::Duration::from_millis(5);
    assert!(rate.allow(end));
    assert!(!rate.allow(end));
}
#[derive(Clone, Debug, Default)]
pub struct NetworkStats {
    pub ping_ms: f32,
    pub jitter_ms: f32,
    pub loss: f32,
    pub tick_ms: f32,
    pub in_bytes: u64,
    pub out_bytes: u64,
    last_ping: Option<f32>,
    last_seq: Option<u32>,
    pub received: u64,
    pub missing: u64,
}
impl NetworkStats {
    pub fn packet(&mut self, seq: u32) {
        if let Some(prev) = self.last_seq {
            let diff = seq.wrapping_sub(prev);
            if diff == 0 || diff > 0x7fff_ffff {
                return;
            }
            self.missing += u64::from(diff - 1);
            self.loss = 0.93 * self.loss + 0.07 * (diff - 1) as f32 / diff as f32;
        }
        self.received += 1;
        self.last_seq = Some(seq)
    }
    pub fn pong(&mut self, rtt: Duration) {
        let p = rtt.as_secs_f32() * 1000.;
        if let Some(last) = self.last_ping {
            self.jitter_ms += ((p - last).abs() - self.jitter_ms) / 16.;
            self.ping_ms += (p - self.ping_ms) * 0.125;
        } else {
            self.ping_ms = p;
        }
        self.last_ping = Some(p)
    }
}

/// Bounded monotonic input buffer. At most one simulated command per server
/// tick. Duplicate or stale packets can never grant extra movement time.
#[derive(Debug)]
pub struct Commands<T> {
    pub consumed: u32,
    queued: BTreeMap<u32, T>,
    capacity: u32,
}
impl<T> Commands<T> {
    pub fn new(capacity: u32) -> Self {
        Self {
            consumed: 0,
            queued: BTreeMap::new(),
            capacity,
        }
    }
    pub fn push(&mut self, seq: u32, value: T) -> bool {
        if seq <= self.consumed || seq - self.consumed > self.capacity {
            return false;
        }
        if let std::collections::btree_map::Entry::Vacant(e) = self.queued.entry(seq) {
            e.insert(value);
            true
        } else {
            false
        }
    }
    pub fn backlog(&self) -> usize {
        self.queued.len()
    }
    /// Drop all outstanding input while keeping the cumulative acknowledgement.
    pub fn discard(&mut self) {
        if let Some((seq, _)) = self.queued.last_key_value() {
            self.consumed = *seq;
        }
        self.queued.clear();
    }
    pub fn pop(&mut self) -> Option<T> {
        let (s, v) = self.queued.pop_first()?;
        self.consumed = s;
        Some(v)
    }
    pub fn clear(&mut self) {
        self.queued.clear();
        self.consumed = 0
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_the_oldest_ack_until_encoding_and_reuse_all_slots() -> Result<()> {
        let mut packet = [0; MAX_PACKET];
        let mut history = History::default();
        let mut output = Vec::with_capacity(MAX_PACKET);
        let scratch = output.as_ptr();
        let mut slots = Vec::new();
        for tick in 1u32..=256 {
            let mut state = [33u8; 512];
            state[0] = tick as u8;
            state[420] = (tick / 2) as u8;
            let ack = tick.saturating_sub(64);
            let prior = history.get(ack).map(<[u8]>::to_vec);
            let current = pack(&state.as_slice())?;
            let change = history.snapshot(tick, ack, &state.as_slice(), &mut packet, output)?;
            assert_eq!(change.base, ack);
            assert_eq!(change.decode(prior.as_deref())?, current);
            assert_eq!(change.data.as_ptr(), scratch);
            output = change.data;
            let stored = history.get(tick).unwrap();
            assert_eq!(stored, current);
            if ack == 0 {
                slots.push(stored.as_ptr());
            } else {
                assert!(history.get(ack).is_none());
                assert_eq!(slots[(tick as usize - 1) % 64], stored.as_ptr());
            }
        }
        assert_eq!(history.0.len(), 64);
        Ok(())
    }

    #[test]
    fn short_packet_leaves_ack_history_intact_and_unknown_ack_sends_full_state() -> Result<()> {
        let mut history = History::default();
        for seq in 1..=64 {
            history.insert(seq, vec![44; 10]);
        }
        assert!(
            history
                .snapshot(65, 1, &42u64, &mut [], Vec::new())
                .is_err()
        );
        assert_eq!(history.get(1), Some([44; 10].as_slice()));
        assert!(history.get(65).is_none());
        let old = vec![0xbb; MAX_PACKET];
        let update = history.snapshot(65, 96, &42u64, &mut [0; 16], old)?;
        assert_eq!(update.base, 0);
        assert_eq!(update.data, [42]);
        assert_eq!(history.get(65), Some([42].as_slice()));
        Ok(())
    }

    #[test]
    fn raw_and_delta_crossover_keeps_the_existing_wire_format() -> Result<()> {
        let previous = [0; 10];
        let mut state = [0; 10];
        state[7..].fill(3);
        let update = Delta::encode(&state, Some((1, &previous)))?;
        assert_eq!(update.base, 1);
        assert_eq!(update.data, [7, 3, 3, 3, 3]);
        state[6] = 3;
        let full = Delta::encode_reusing(&state, Some((1, &previous)), update.data)?;
        assert_eq!(full.base, 0);
        assert_eq!(full.data, state);
        Ok(())
    }

    #[test]
    fn delta_bounds_and_roundtrip() {
        for n in [0, 3, 254, 255, 256, 511, 888, 2345] {
            let prev = vec![7u8; n];
            let mut cur = prev.clone();
            for i in (0..n).step_by(211) {
                cur[i] = 11
            }
            cur.extend_from_slice(&[1, 2, 3]);
            let packet = Delta::encode(&cur, Some((11, &prev))).unwrap();
            assert_eq!(packet.decode(Some(&prev)).unwrap(), cur);
            if n >= 254 {
                assert!(packet.data.len() < n / 3);
                assert!(packet.decode(None).is_err())
            }
        }
        let d = Delta {
            base: 1,
            length: 8,
            data: vec![0, 99],
        };
        assert!(d.decode(Some(&[])).is_err());
    }
    #[test]
    fn single_packet_matches_fragmented_encoder_and_borrows_payload() -> Result<()> {
        let mut dst = [0xab; MTU];
        for len in [2, 3, 123, 445, CHUNK - 2] {
            let data = vec![79u8; len];
            let encoded = pack(&data)?;
            let mut raw = vec![];
            fragment(&encoded, 65538, |bytes| raw.extend_from_slice(bytes))?;
            let bytes = datagram(&data, 65538, &mut dst)?;
            assert_eq!(bytes, raw);
            let decoded = Assembler::default().push(bytes, false)?.unwrap();
            assert!(matches!(decoded, Cow::Borrowed(_)));
            assert_eq!(unpack::<Vec<u8>>(&decoded)?, data);
        }
        assert!(datagram(&vec![0u8; CHUNK], 1, &mut dst).is_err());
        assert!(datagram(&(), 1, &mut dst).is_err());
        let bytes = datagram(&7u32, 12, &mut dst)?;
        let mut bad = bytes.to_vec();
        bad[HEADER] ^= 1;
        assert!(Assembler::default().push(&bad, false).is_err());
        Ok(())
    }
    #[test]
    fn udp_reordered_and_corrupted() {
        let data = vec![66; 3200];
        let mut packets = vec![];
        fragment(&data, 17, |d| packets.push(d.to_vec())).unwrap();
        let mut a = Assembler::default();
        assert!(a.push(&packets[0], false).is_err());
        for i in [2, 2, 0] {
            assert!(a.push(&packets[i], true).unwrap().is_none())
        }
        assert_eq!(a.push(&packets[1], true).unwrap().unwrap(), data);
        packets[0][14] = 99;
        assert!(a.push(&packets[0], true).is_err());
    }
    #[test]
    fn reliable_duplicate() {
        let mut ch = Channel::default();
        ch.queue(5);
        ch.queue(8);
        let id = ch.batch(1, 64)[0].id;
        assert!(ch.accept(id));
        assert!(!ch.accept(id));
        ch.confirm(99);
        assert_eq!(ch.backlog(), 2);
        ch.confirm(ch.ack());
        assert_eq!(ch.batch(1, 64)[0].payload, 8);
    }
    #[test]
    fn window_repeats_prefix_and_never_confirms_an_unsent_sequence() {
        let mut tx = Channel::<u8>::default();
        let mut rx = Channel::<u8>::default();
        for i in 1..=12 {
            assert!(tx.queue(i));
        }
        let first = tx.batch(8, 8);
        assert_eq!(first.len(), 4);
        tx.confirm(5);
        assert_eq!(tx.backlog(), 12);
        assert!(!rx.accept(first[2].id));
        for item in first {
            assert!(rx.accept(item.id));
        }
        let more = tx.batch(8, 64);
        assert_eq!(more.into_iter().filter(|r| rx.accept(r.id)).count(), 4);
        tx.confirm(rx.ack());
        assert_eq!(tx.backlog(), 4);
        tx.confirm(4);
        assert_eq!(tx.batch(8, 64)[0].payload, 9);
    }
    #[test]
    fn enforce_tick() {
        let mut b = Commands::new(64);
        assert!(!b.push(789, 1));
        b.push(3, 7);
        b.push(2, 8);
        assert_eq!(b.pop(), Some(8));
        assert!(!b.push(2, 12));
        assert_eq!(b.pop(), Some(7))
    }
}
