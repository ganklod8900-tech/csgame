//! Four actual UDP endpoints. Lose every snapshot at one ally for a short
//! interval and prove the authoritative mark recovers without reaching opponents.
use anyhow::{Result, ensure};
use breakwater_server::{Config, Host};
use bw_modes::{Mode, Phase, Rules};
use bw_session::connection::Connection;
use bw_shared::{
    Command, Level, Venue,
    callouts::{Intent, Request},
    wire::Action,
};
use std::{net::UdpSocket, path::Path};
use tide_core::Look;

#[test]
fn callout_survives_loss_and_expires_only_in_the_senders_squad() -> Result<()> {
    for (venue, hz, mode) in [
        (Venue::Caldera, 64, Mode::Relay),
        (Venue::Fjell, 128, Mode::TeamDeathmatch),
    ] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let l = Level::load_at(&root, venue)?;
        let mut host = Host::new(
            Config {
                map: venue,
                bots: false,
                wait_for_players: 4,
                rules: Rules {
                    hz,
                    mode,
                    buy: 0.125,
                    ..Default::default()
                },
                ..Default::default()
            },
            &root,
        )?;
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        socket.set_nonblocking(true)?;
        let mut clients = (0..4)
            .map(|i| Connection::connect(socket.local_addr()?, &format!("Scout{i}"), &l))
            .collect::<Result<Vec<_>>>()?;
        let tick = |host: &mut Host, clients: &mut [Connection]| -> Result<()> {
            for c in clients {
                c.update(
                    &l,
                    Command::idle(Look {
                        yaw: 0.,
                        pitch: -1.18,
                    }),
                )?;
            }
            host.tick(&socket)
        };
        for _ in 0..36 {
            tick(&mut host, &mut clients)?;
            if clients
                .iter()
                .all(|c| c.frame.as_ref().is_some_and(|f| f.status.fighting()))
            {
                break;
            }
        }
        ensure!(host.humans() == 4 && host.arena.frame.status.fighting());
        let owner = clients[0].id.unwrap();
        let ally = (1..4)
            .find(|&i| clients[i].id.unwrap() / 5 == owner / 5)
            .unwrap();
        let frame = clients[0].frame.as_ref().unwrap();
        let req = Request {
            slot: owner as u8,
            tick: frame.tick,
            round: frame.status.round,
            intent: Intent::Danger,
        };
        let expected = host.arena.frame.callout_point(&l, owner).unwrap();
        clients[ally].conditions.loss_every = 1;
        assert!(clients[0].request(Action::Mark(req)));
        for _ in 0..6 {
            tick(&mut host, &mut clients)?;
        }
        assert!(clients[ally].marks.iter().next().is_none());
        let signal = host.arena.squad_marks(owner).0[owner % 5].unwrap();
        assert_eq!(signal.point, expected);
        assert_eq!(signal.intent, Intent::Danger);
        // Use the simulation clock, independent of render or capture speed.
        let before = host.arena.frame.tick;
        assert!(before - signal.tick < 2 * u32::from(hz));
        let observed_tick = clients[0].newest_tick;
        assert!(clients[0].request(Action::Mark(Request {
            tick: observed_tick,
            intent: Intent::Rally,
            ..req
        })));
        clients[ally].conditions.loss_every = 0;
        for _ in 0..10 {
            tick(&mut host, &mut clients)?;
        }
        for (i, c) in clients.iter().enumerate() {
            let friendly = i == 0 || i == ally;
            assert_eq!(c.marks.iter().next().copied(), friendly.then_some(signal));
        }
        assert_eq!(clients[0].unacked(), 0);
        assert_eq!(host.arena.squad_marks(owner).0[owner % 5], Some(signal));
        // A forged source slot is not an instruction to control someone else.
        assert!(clients[ally].request(Action::Mark(req)));
        for _ in 0..6 {
            tick(&mut host, &mut clients)?;
        }
        assert_eq!(host.arena.squad_marks(owner).iter().count(), 1);
        host.arena.frame.status.phase = Phase::End;
        host.arena.frame.status.remaining = 2.;
        for _ in 0..6 {
            tick(&mut host, &mut clients)?;
        }
        assert!(clients.iter().all(|c| c.marks.iter().next().is_none()));
    }
    Ok(())
}
