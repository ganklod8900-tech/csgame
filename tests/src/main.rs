//! Real UDP soak client. Exits with failure if traffic never produces verifiable state.
mod radio;
mod relay;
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
    let root = tide_core::asset_dir();
    let recording =
        |path: &str| Level::load_at(&root, replay::Reader::venue(Path::new(path), &root)?);
    let args: Vec<_> = std::env::args().collect();
    if let Some(path) = args.get(1).and_then(|s| s.strip_prefix("relay-replay=")) {
        return relay::review(&recording(path)?, Path::new(path));
    }
    if let Some(path) = args.get(1).and_then(|s| s.strip_prefix("replay=")) {
        let level = recording(path)?;
        let mut r = replay::Reader::open(Path::new(path), &level)?;
        if args.get(2).is_some_and(|s| s == "--highlights") {
            // The same lead times used in the client event browser, with
            // one-based player slots for --pov. Keep stdout machine readable.
            let mut cuts = Vec::new();
            for mark in r.highlights(|| false)? {
                use replay::KeyMoment::*;
                let (event, detail) = match mark.event {
                    Round { attack } => ("round", serde_json::json!({"attack":attack})),
                    Kill {
                        attacker,
                        victim,
                        weapon,
                        head,
                    } => (
                        "kill",
                        serde_json::json!({"attacker":attacker,"victim":victim,"weapon":weapon,"head":head}),
                    ),
                    Plant { site } => ("plant", serde_json::json!({"site":site})),
                    Defuse { site } => ("defuse", serde_json::json!({"site":site})),
                    Result { score, reason } => {
                        ("result", serde_json::json!({"score":score,"reason":reason}))
                    }
                };
                cuts.push(
                    serde_json::json!({"round":mark.round,"seek":mark.start,"time":mark.time,
                    "pov":mark.camera.map(|slot|slot+1),"event":event,"detail":detail}),
                );
            }
            let index = serde_json::json!({"duration":(r.count()-1) as f64/16., "events":cuts});
            println!("{}", serde_json::to_string_pretty(&index)?);
            return Ok(());
        }
        let bot_demo = args.get(2).is_some_and(|s| s == "--bot-demo");
        let mut prev = 0;
        let mut events = 0;
        for i in 0..r.count() {
            let sample = r.at(i)?;
            if bot_demo {
                ensure!(
                    sample
                        .frame
                        .players
                        .iter()
                        .all(|p| p.bot && !p.name.is_empty()),
                    "Only full bot matches may be packaged as a demo (sample {i})"
                );
            }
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
    let server = &info
        .iter()
        .find(|(a, _, _)| *a == addr)
        .context("No UDP discovery response")?
        .1;
    let hz = server.hz;
    let venue = bw_shared::Venue::matching(&root, server.content)?;
    let level = Level::load_at(&root, venue)?;
    if args.get(2).is_some_and(|arg| arg == "--relay") {
        return relay::play(&level, addr, hz).await;
    }
    let count = args.get(2).map_or(Ok(2), |a| a.parse::<usize>())?;
    ensure!((2..=10).contains(&count), "Expected 2..=10 clients");
    let voice = args.iter().any(|s| s == "--radio");
    ensure!(!voice || count >= 4, "Radio needs at least four clients");
    let mut listeners: Vec<_> = (0..count).map(|_| radio::Listener::new()).collect();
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
        let speaker = clients[0].id;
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
            // The reconnecting client may be an opponent. Also impair
            // the entire receiving squad so audio always sees packet loss.
            if voice
                && i != 0
                && c.id
                    .zip(speaker)
                    .is_some_and(|(id, from)| id / 5 == from / 5)
            {
                c.conditions = Conditions {
                    loss_every: 7,
                    delay_ms: 55,
                };
            }
            c.update(&level, cmd)?;
            if voice {
                if i == 0 {
                    radio::broadcast(c, t, hz as usize)?;
                }
                listeners[i].pump(c, t, hz as usize, speaker)?;
            }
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
        if voice {
            listeners[i].verify(id, clients[0].id.context("No sender")?)?;
        }
        println!(
            "{}",
            serde_json::json!({"client":i,"slot":id,"voice_blocks":listeners[i].delivered,"audible_samples":listeners[i].audible,"tick":f.tick,"snapshots":c.snap_count,"ping_ms":c.stats.ping_ms,"jitter_ms":c.stats.jitter_ms,"loss":c.stats.loss,"missing":c.stats.missing,"received":c.stats.received,"corrections":c.corrections,"reconnects":c.reconnects,"bytes":c.stats.in_bytes,"feet":f.players[id].body.feet})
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
