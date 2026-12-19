//! Synthetic tones go through the release client's real UDP protocol, codec,
//! team gate and jitter queue. This scenario never opens an audio device.
use anyhow::{Result, ensure};
use bw_session::connection::Connection;
use tide_voice::{Block, Output, Playout, RATE};

pub struct Listener {
    output: Output,
    mix: Playout,
    pub delivered: u32,
    pub audible: u32,
    prior: Option<u32>,
}

impl Listener {
    pub fn new() -> Self {
        let (output, mix) = tide_voice::channel();
        Self {
            output,
            mix,
            delivered: 0,
            audible: 0,
            prior: None,
        }
    }
    pub fn pump(
        &mut self,
        c: &mut Connection,
        t: usize,
        hz: usize,
        speaker: Option<usize>,
    ) -> Result<()> {
        let owner = c.id;
        for packet in c.take_radio() {
            let from = packet.sender as usize;
            ensure!(
                Some(from) == speaker && owner.is_some_and(|id| id != from && id / 5 == from / 5),
                "Incorrect radio audience"
            );
            ensure!(packet.block == tone(), "Wrong block in radio payload");
            ensure!(self.prior != Some(packet.seq), "Duplicate audio");
            self.prior = Some(packet.seq);
            ensure!(self.output.push(packet), "Jitter queue overflow");
            self.delivered += 1;
        }
        self.mix.poll();
        let edge = |i: usize| i * RATE as usize / hz;
        for _ in edge(t)..edge(t + 1) {
            let s = self.mix.sample();
            ensure!(s.is_finite() && s.abs() <= 1., "Audio out of bounds");
            self.audible += u32::from(s.abs() > 0.015);
        }
        Ok(())
    }
    pub fn verify(&self, slot: usize, speaker: usize) -> Result<()> {
        if slot != speaker && slot / 5 == speaker / 5 {
            ensure!(
                self.delivered >= 50 && self.audible > 6000,
                "No continuous team radio on slot {slot}"
            );
        } else {
            ensure!(
                self.delivered == 0 && self.audible == 0,
                "Radio escaped its squad"
            );
        }
        Ok(())
    }
}
fn tone() -> Block {
    // 500 Hz, exactly ten periods per block.
    Block::encode(&std::array::from_fn(|i| {
        (12000. * (std::f32::consts::TAU * i as f32 / 32.).sin()) as i16
    }))
}
pub fn broadcast(c: &mut Connection, t: usize, hz: usize) -> Result<()> {
    let n = t * 50 / hz;
    if ((40..90).contains(&n) || (170..220).contains(&n)) && n != (t - 1) * 50 / hz {
        ensure!(c.voice(tone())?, "Source was not joined at block {n}");
    }
    Ok(())
}
