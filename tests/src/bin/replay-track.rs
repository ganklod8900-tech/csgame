//! Export a player's steps and objective distances from an offline replay.
//! CSV has no names or network addresses. No connection to a running match.
use anyhow::{Context, Result, ensure};
use bw_shared::{Level, replay::Reader};
use std::{
    io::{self, BufWriter, Write},
    path::Path,
};

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let file = args
        .next()
        .context("replay-track FILE.replay SLOT [ROUND]")?;
    let slot: usize = args
        .next()
        .context("Need player slot 0..9")?
        .to_string_lossy()
        .parse()?;
    ensure!(slot < 10, "Need player slot 0..9");
    let round: Option<u16> = args
        .next()
        .map(|v| v.to_string_lossy().parse())
        .transpose()?;
    let root = tide_core::asset_dir();
    let level = Level::load_at(&root, Reader::venue(Path::new(&file), &root)?)?;
    let mut reader = Reader::open(Path::new(&file), &level)?;
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "tick,round,phase,x,y,z,speed,grounded,alive,distance_a,distance_b,distance_device,can_use,using,yaw,use_fraction"
    )?;
    for i in 0..reader.count() {
        let frame = reader.at(i)?.frame;
        let s = frame.status;
        if round.is_some_and(|r| r != s.round) {
            continue;
        }
        let p = &frame.players[slot];
        let pos = p.body.feet;
        let zone = |index: usize| pos.distance(level.world.map.sites[index].center);
        let distance = s
            .device
            .map(|d| format!("{:.3}", d.distance(pos)))
            .unwrap_or_default();
        writeln!(
            out,
            "{},{},{:?},{:.3},{:.3},{:.3},{:.3},{},{},{:.3},{:.3},{},{},{},{:.3},{:.5}",
            frame.tick,
            s.round,
            s.phase,
            pos.x,
            pos.y,
            pos.z,
            p.body.velocity.length(),
            p.body.grounded,
            p.alive(),
            zone(0),
            zone(1),
            distance,
            frame.can_interact(&level, slot),
            s.actor == Some(slot as u8),
            p.look.yaw,
            if s.actor == Some(slot as u8) {
                s.progress
            } else {
                0.
            }
        )?;
    }
    out.flush()?;
    Ok(())
}
