//! Real UDP soak client. Exits with failure if traffic never produces verifiable state.
use anyhow::{Context, Result, ensure};
use bw_session::connection::{Conditions, Connection, probe};
use bw_shared::{
    Command, Level,
    arena::Purchase,
    replay,
    wire::{Action, Notice},
};
use std::{
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let level = Level::load(&tide_core::asset_dir())?;
    let args: Vec<_> = std::env::args().collect();
    if let Some(path) = args.get(1).and_then(|s| s.strip_prefix("replay=")) {
        let mut r = replay::Reader::open(Path::new(path), &level)?;
        let mut prev = 0;
        let mut events = 0;
        for i in 0..r.count() {
            let sample = r.at(i)?;
            ensure!(sample.frame.tick > prev, "Nonmonotonic tick");
            prev = sample.frame.tick;
            events += sample.events.len();
        }
        println!(
            "{} frames / {events} events / last tick {prev} / {} Hz",
            r.count(),
            r.rules.hz
        );
        return Ok(());
    }
    let addr: SocketAddr = args.get(1).context("Expected server IP:PORT")?.parse()?;
    let info = probe(&[addr], Duration::from_millis(180))?;
    ensure!(!info.is_empty(), "No UDP discovery response");
    let hz = info[0].1.hz;
    let count = args.get(2).map_or(Ok(2), |a| a.parse::<usize>())?;
    ensure!((2..=10).contains(&count), "Expected 2..=10 clients");
    let mut clients: Vec<_> = (0..count)
        .map(|i| Connection::connect(addr, &format!("Test{i}"), &level))
        .collect::<Result<Vec<_>>>()?;
    clients[1].conditions = Conditions {
        loss_every: 7,
        delay_ms: 55,
    };
    let start = Instant::now();
    let mut interval = tokio::time::interval(Duration::from_secs_f64(1. / hz as f64));
    let (mut buy, mut received, mut report, mut resume, mut post, mut moved) =
        (false, false, false, false, false, false);
    let mut starting = None;
    let mut slot = None;
    for t in 0..(hz as usize * 5) {
        interval.tick().await;
        for (i, c) in clients.iter_mut().enumerate() {
            let mut cmd = Command::default();
            let elapsed = t as f32 / hz as f32;
            if let Some(frame) = &c.frame
                && let Some(id) = c.id
            {
                cmd.look = frame.players[id].look;
                cmd.motion.axis.y = if elapsed < 4. { 1. } else { 0. };
                cmd.trigger.fire = elapsed > 2.1 && t % 19 == 0;
                if i == 0 {
                    let pos = frame.players[id].body.feet;
                    let init = *starting.get_or_insert(pos);
                    if init.distance(pos) > 0.75 {
                        moved = true
                    }
                }
                if i == 1 {
                    if !report && elapsed > 0.25 {
                        slot = Some(id);
                        c.request(Action::Buy(Purchase::Plate));
                        c.request(Action::Say("link check 17".into()));
                        c.request(Action::Report {
                            target: 0,
                            reason: "integration check".into(),
                        });
                        report = true;
                    }
                    if elapsed >= 2.4 && !resume {
                        c.reconnect();
                        resume = true;
                    }
                    if resume && elapsed > 3.2 && c.id == slot && c.newest_tick > 0 {
                        post = true
                    }
                }
            }
            c.update(&level, cmd)?;
            for n in c.notices() {
                match n {
                    Notice::Line { text, .. } if text == "link check 17" && i == 0 => {
                        received = true
                    }
                    Notice::Purchase { ok } if i == 1 => buy = ok,
                    _ => {}
                }
            }
        }
    }
    for (i, c) in clients.iter().enumerate() {
        let (f, _) = c.presentation().context("No state")?;
        let id = c.id.unwrap();
        println!(
            "{}",
            serde_json::json!({"client":i,"slot":id,"tick":f.tick,"snapshots":c.snap_count,"ping_ms":c.stats.ping_ms,"jitter_ms":c.stats.jitter_ms,"loss":c.stats.loss,"missing":c.stats.missing,"received":c.stats.received,"corrections":c.corrections,"reconnects":c.reconnects,"bytes":c.stats.in_bytes,"feet":f.players[id].body.feet})
        );
        ensure!(c.snap_count > 70 && c.last_seq > 0, "too few snapshots");
    }
    println!(
        "Elapsed {:.3}s @ {hz} Hz, armor={buy}, chat={received}, reconnect={post}, moved={moved}",
        start.elapsed().as_secs_f32()
    );
    ensure!(
        buy && received && post && moved && clients[1].stats.missing > 0,
        "integration check failed"
    );
    Ok(())
}
