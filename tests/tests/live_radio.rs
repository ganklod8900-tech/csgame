//! Four real client session workers, an authoritative match and real UDP.
//! The only virtual devices here are a tone source and the four speakers.
use anyhow::{Context, Result, ensure};
use breakwater_server::{Config, Host};
use bw_session::{Live, MatchKind};
use bw_shared::wire::Action;
use std::{
    net::UdpSocket,
    path::Path,
    time::{Duration, Instant},
};
use tide_voice::{Block, Playout, Source};

struct Player {
    live: Live,
    slot: Option<usize>,
    ear: Playout,
    heard: usize,
}
struct Match {
    socket: UdpSocket,
    server: Host,
    clients: Vec<Player>,
}
impl Match {
    fn tick(&mut self) -> Result<()> {
        self.server.tick(&self.socket)?;
        for p in &mut self.clients {
            if let Some(v) = p.live.read(&mut vec![])? {
                p.slot = Some(v.id);
            }
            p.ear.poll();
            for _ in 0..tide_voice::RATE / 64 {
                p.heard += usize::from(p.ear.sample().abs() > 0.03);
            }
        }
        std::thread::sleep(Duration::from_micros(15625));
        Ok(())
    }
    fn until(&mut self, ready: impl Fn(&Self) -> bool) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(6);
        while !ready(self) {
            ensure!(Instant::now() < deadline, "Lobby or team change timed out");
            self.tick()?;
        }
        Ok(())
    }
    fn send(&mut self, source: &Source, audience: &[usize]) -> Result<()> {
        let block = Block::encode(&[12000; tide_voice::SAMPLES]);
        for p in &mut self.clients {
            p.heard = 0;
        }
        for t in 0..43 {
            if t < 28 && (t + 1) * 50 / 64 != t * 50 / 64 {
                ensure!(source.push(block), "Push-to-talk gate closed");
            }
            self.tick()?;
        }
        for (i, p) in self.clients.iter().enumerate() {
            if audience.contains(&i) {
                ensure!(p.heard > 2500, "Too few samples on {i}: {}", p.heard);
            } else {
                ensure!(p.heard == 0, "Audio leaked to {i}: {}", p.heard);
            }
        }
        Ok(())
    }
}
#[test]
fn held_key_does_not_follow_a_player_across_teams() -> Result<()> {
    // Cargo runs this single integration test in its own process.
    std::env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))?;
    let socket = UdpSocket::bind("127.0.0.1:0")?;
    socket.set_nonblocking(true)?;
    let server = Host::new(
        Config {
            bots: false,
            wait_for_players: 4,
            ..Config::default()
        },
        &tide_core::asset_dir(),
    )?;
    let mut clients = vec![];
    for i in 0..4 {
        let (out, ear) = tide_voice::channel();
        let live = Live::launch_with_audio(
            MatchKind::Remote(socket.local_addr()?),
            format!("Relay{i}"),
            Some(out),
        )?;
        clients.push(Player {
            live,
            slot: None,
            ear,
            heard: 0,
        });
    }
    let mut game = Match {
        clients,
        server,
        socket,
    };
    game.until(|m| m.server.humans() == 4 && m.clients.iter().all(|p| p.slot.is_some()))?;
    let radio = game.clients[0].live.radio.clone().unwrap();
    let old = game.clients[0].slot.unwrap();
    let (friends, others): (Vec<_>, Vec<_>) =
        (1..4).partition(|&i| game.clients[i].slot.unwrap() / 5 == old / 5);
    ensure!(friends.len() == 1 && others.len() == 2);
    let source = radio.begin(old).context("No radio lease")?;
    game.send(&source, &friends)?;
    let listener = game.clients[friends[0]].live.radio.clone().unwrap();
    listener.output.toggle_mute(old);
    game.send(&source, &[])?;
    let tx = radio.stats();
    let rx = listener.stats();
    assert!(tx.sent >= 30 && tx.received == 0);
    assert!(rx.received >= 30 && rx.sent == 0);
    assert_eq!(rx.playback_overflows, 0);
    assert_eq!(tx.capture_overflows, 0);
    listener.output.toggle_mute(old);
    game.send(&source, &friends)?;
    game.clients[0].live.action(Action::SwitchTeam);
    game.until(|m| m.clients[0].slot.is_some_and(|i| i / 5 != old / 5))?;
    assert!(!source.active());
    assert!(!source.push(Block::default()));
    assert!(radio.begin(old).is_none());
    let new = game.clients[0].slot.unwrap();
    let fresh = radio.begin(new).context("New team not ready")?;
    game.send(&fresh, &others)?;
    drop(game);
    assert!(!fresh.active());
    assert!(radio.begin(new).is_none());
    Ok(())
}
