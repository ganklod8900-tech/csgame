//! Mono radio codec and bounded playout. No device or graphics dependencies.
//! An independently decodable 20 ms block survives packet loss without a
//! decoder state exchange. The step table is the standard IMA ADPCM table.
mod capture;
pub use capture::{Input, Pending, Source, uplink};
mod playout;
pub use playout::{Output, Playout, channel};
use serde::{Deserialize, Serialize};

pub const RATE: u32 = 16_000;
pub const SAMPLES: usize = 320;
pub type Pcm = [i16; SAMPLES];

const ADJUST: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct Block {
    first: i16,
    index: u8,
    // Fixed-size rows avoid any length prefix or allocation on input.
    codes: [[u8; 20]; 8],
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Packet {
    pub sender: u8,
    pub stream: u32,
    pub seq: u32,
    pub block: Block,
}
struct Predictor {
    level: i32,
    index: usize,
}
impl Predictor {
    fn apply(&mut self, code: u8) -> i16 {
        let step = STEPS[self.index];
        let mut change = step >> 3;
        for bit in 0..3 {
            if (code & (1 << bit)) != 0 {
                change += step >> (2 - bit);
            }
        }
        let change = if code & 8 != 0 { -change } else { change };
        self.index = (self.index as i32 + ADJUST[code as usize & 7]).clamp(0, 88) as usize;
        self.level = (self.level + change).clamp(-32768, 32767);
        self.level as i16
    }
    fn quantize(&mut self, sample: i16) -> u8 {
        let diff = i32::from(sample) - self.level;
        let mut code = if diff < 0 { 8 } else { 0 };
        let mut remaining = diff.abs();
        let mut step = STEPS[self.index];
        for bit in [4, 2, 1] {
            if remaining >= step {
                code |= bit;
                remaining -= step;
            }
            step >>= 1;
        }
        self.apply(code);
        code
    }
}

impl Block {
    pub fn valid(&self) -> bool {
        self.index <= 88 && self.codes[7][19] & 0xf0 == 0
    }
    pub fn encode(pcm: &Pcm) -> Self {
        let step = pcm[..10]
            .windows(2)
            .map(|s| i32::from(s[0].abs_diff(s[1])))
            .max()
            .unwrap();
        let index = STEPS.partition_point(|&v| v < step).min(88);
        let mut pred = Predictor {
            level: i32::from(pcm[0]),
            index,
        };
        let mut block = Self {
            first: pcm[0],
            index: index as u8,
            ..Self::default()
        };
        for (i, chunk) in pcm[1..].chunks(2).enumerate() {
            let mut bits = pred.quantize(chunk[0]);
            if chunk.len() == 2 {
                bits |= pred.quantize(chunk[1]) << 4;
            }
            block.codes[i / 20][i % 20] = bits;
        }
        block
    }
    pub fn decode(&self) -> Option<Pcm> {
        if !self.valid() {
            return None;
        }
        let mut out = [0; SAMPLES];
        out[0] = self.first;
        let mut pred = Predictor {
            level: i32::from(self.first),
            index: self.index as usize,
        };
        for (i, chunk) in out[1..].chunks_mut(2).enumerate() {
            let bits = self.codes[i / 20][i % 20];
            chunk[0] = pred.apply(bits & 15);
            if chunk.len() == 2 {
                chunk[1] = pred.apply(bits >> 4);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_packets_and_saturating_decoder() {
        assert_eq!(Block::encode(&[0; SAMPLES]).decode().unwrap(), [0; SAMPLES]);
        let mut bad = Block {
            index: 89,
            ..Default::default()
        };
        assert!(bad.decode().is_none());
        bad.index = 0;
        bad.codes[7][19] = 0xf0;
        assert!(bad.decode().is_none());
        let pcm = std::array::from_fn(|i| if i % 2 == 1 { i16::MAX } else { i16::MIN });
        let high = Block::encode(&pcm);
        assert!(high.valid());
        assert_eq!(high.decode().unwrap()[0], i16::MIN);
    }
    #[test]
    fn radio_roundtrip_signal_quality() {
        let mut signal = 0.;
        let mut noise = 0.;
        for n in 0..50 {
            let input = std::array::from_fn(|i| {
                let t = ((i + n * SAMPLES) as f64) * std::f64::consts::TAU / RATE as f64;
                (13000. * (t * 286.).sin() + 3600. * (t * 1304.).cos() + 2200. * (t * 2330.).sin())
                    as i16
            });
            let output = Block::encode(&input).decode().unwrap();
            for (s, t) in input.into_iter().zip(output) {
                signal += f64::from(s).powi(2);
                noise += (f64::from(s) - f64::from(t)).powi(2);
            }
        }
        let db = 10. * (signal / noise).log10();
        assert!(db > 25., "{db} dB");
    }
}
