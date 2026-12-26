//! Objective circuit using ordinary inputs. Only the replay verifier can
//! read the server's full state. The pilots use their assigned snapshot.
use anyhow::{Context, Result, ensure};
use bw_modes::{Mode, Phase, Reason, Rules, Status};
use bw_session::connection::{Conditions, Connection};
use bw_shared::{
    Command, Event, Level,
    arena::{Frame, Purchase},
    replay,
    wire::{Action, Notice},
};
use glam::Vec3;
use serde_json::{Value, json};
use std::{
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
use tide_core::Look;
use tide_nav::{NavMesh, Search};

fn rounds(r: Rules) -> u16 {
    2 * u16::from(r.half)
}
fn expected(round: u16, r: Rules) -> ([u16; 2], Reason) {
    // Alternate winners, then run the clock down on the final defense.
    let end = rounds(r);
    if round == end {
        let half = end / 2;
        return ([half + 1, half - 1], Reason::Timeout);
    }
    let attacker = u16::from(round > u16::from(r.half));
    let reason = if (round - 1) % 2 == attacker {
        Reason::Detonated
    } else {
        Reason::Disarmed
    };
    ([round.div_ceil(2), round / 2], reason)
}
fn check_score(s: Status, r: Rules) -> Result<()> {
    let (score, reason) = expected(s.round, r);
    ensure!(
        s.score == score && s.reason == Some(reason),
        "Unexpected score in round {}: {:?} {:?}, expected {score:?} {reason:?}",
        s.round,
        s.score,
        s.reason
    );
    ensure!(
        s.attack == u8::from(s.round > u16::from(r.half)),
        "Side switch missing"
    );
    Ok(())
}

#[derive(Default)]
struct Pilot {
    goal: Option<Vec3>,
    waypoints: Vec<Vec3>,
    cursor: usize,
    refresh: u32,
    search: Search,
}
impl Pilot {
    fn input(&mut self, id: usize, l: &Level, nav: &NavMesh, f: &Frame, r: Rules) -> Command {
        let p = &f.players[id];
        let mut cmd = Command::idle(p.look);
        let s = f.status;
        if !s.fighting() || !p.alive() {
            self.goal = None;
            return cmd;
        }
        if !id.is_multiple_of(5) {
            // Keep the supporting clients active and exercise ordinary
            // recoil, firing and reload replication into the outer wall.
            let secs = f.tick as f32 / r.hz as f32;
            let spawn = l
                .world
                .map
                .spawns
                .iter()
                .find(|spt| spt.side == (p.side ^ s.attack))
                .expect("validated team spawn");
            cmd.look = Look {
                yaw: spawn.yaw - std::f32::consts::PI,
                pitch: 0.,
            };
            cmd.motion.axis.x = (secs * 2. + id as f32).cos() * 0.4;
            cmd.motion.duck = secs % 5.0 < 0.5;
            cmd.trigger.fire = f.tick % (r.hz as u32 / 2) == id as u32;
            cmd.trigger.reload = p.kit.gun().ammo == 0;
            return cmd;
        }
        if s.round == rounds(r) {
            return cmd;
        }
        let site = (s.round as usize - 1) % 2;
        let atk = p.side == s.attack;
        let reason = expected(s.round, r).1;
        if s.phase == Phase::Armed && (atk || reason != Reason::Disarmed) {
            return cmd;
        }
        let goal = s.device.unwrap_or(l.world.map.sites[site].center);
        let me = p.body.feet;
        let range = me.distance(goal);
        if f.can_interact(l, id)
            && (s.phase == Phase::Armed || range < 1.45 || s.actor == Some(id as u8))
        {
            cmd.interact = true;
            return cmd;
        }
        if range < 0.42 {
            return cmd;
        }
        if self.goal != Some(goal) || f.tick >= self.refresh {
            self.waypoints = nav.route(me, goal, &mut self.search);
            self.goal = Some(goal);
            self.cursor = 0;
            self.refresh = f.tick + r.hz as u32;
        }
        while self.cursor < self.waypoints.len()
            && (self.waypoints[self.cursor] - me).with_y(0.).length() < 0.28
        {
            self.cursor += 1;
        }
        let point = self.waypoints.get(self.cursor).copied().unwrap_or(goal);
        let towards = (point - me).with_y(0.);
        cmd.look = Look::aim(towards);
        cmd.motion.axis.y = 1.;
        cmd
    }
}
#[derive(Default)]
struct Ledger {
    slot: Option<usize>,
    bought: bool,
    paid: bool,
    said: u16,
    heard: u16,
    last: Option<(u16, Phase)>,
    score: Vec<Value>,
    end: Option<u32>,
    swapped: bool,
}
impl Ledger {
    fn observe(&mut self, c: &mut Connection, trace: bool) -> Result<()> {
        for n in c.notices() {
            match n {
                Notice::Purchase { ok } => {
                    ensure!(ok && !self.paid, "Missing or duplicate plate");
                    self.paid = true;
                }
                Notice::Line {
                    from: Some(0),
                    text,
                } if text.starts_with("Circuit ") => {
                    self.heard += 1;
                    ensure!(
                        text == format!("Circuit {}", self.heard),
                        "Unordered or repeated chat: {text}"
                    );
                }
                _ => {}
            }
        }
        let (Some(id), Some(f)) = (c.id, c.frame.as_ref()) else {
            return Ok(());
        };
        if c.waiting_for > 0 {
            return Ok(());
        }
        ensure!(id == *self.slot.get_or_insert(id), "Reconnect changed slot");
        let s = f.status;
        let r = c.rules;
        ensure!(
            r.mode == Mode::Relay && r.half >= 2,
            "Expected relay circuit"
        );
        let phase = (s.round, s.phase);
        if trace && self.last != Some(phase) {
            eprintln!(
                "server tick {}: round {}, {:?}, n={} score={:?}, A/B={}, runner={:.1?}",
                f.tick, s.round, s.phase, s.attack, s.score, s.site, f.players[id].body.feet
            );
        }
        if self.last != Some(phase) {
            match s.phase {
                Phase::Buy => {
                    ensure!(
                        s.round == self.score.len() as u16 + 1,
                        "Skipped round, slot {id}"
                    );
                    if s.round == u16::from(r.half) + 1 {
                        ensure!(
                            s.attack == 1 && f.players[id].credits == 900,
                            "Incorrect halftime reset, slot {id}"
                        );
                        self.swapped = true
                    }
                }
                Phase::Armed => ensure!(
                    s.site == (s.round % 2 == 0) as u8,
                    "Wrong objective in round {}",
                    s.round
                ),
                Phase::End => {
                    check_score(s, r)?;
                    ensure!(s.round == self.score.len() as u16 + 1);
                    self.score.push(json!({"round":s.round,"attack":s.attack,"score":s.score,"reason":s.reason}));
                }
                Phase::Final => {
                    check_score(s, r)?;
                    ensure!(
                        s.victor == Some(0)
                            && self.swapped
                            && self.paid
                            && self.heard == rounds(r)
                            && self.score.len() == rounds(r) as usize,
                        "Incomplete match on slot {id}, heard {} lines",
                        self.heard
                    );
                    self.end = Some(f.tick);
                }
                _ => {}
            }
            self.last = Some(phase);
        }
        if !self.bought && s.phase == Phase::Buy && s.round == 1 {
            ensure!(c.request(Action::Buy(Purchase::Plate)));
            self.bought = true
        }
        if id == 0 && s.phase == Phase::Live && s.round > self.said {
            ensure!(c.request(Action::Say(format!("Circuit {}", s.round))));
            self.said = s.round
        }
        Ok(())
    }
}

pub async fn play(l: &Level, addr: SocketAddr, hz: u16) -> Result<()> {
    ensure!(addr.ip().is_loopback(), "Match benchmark requires loopback");
    let nav = NavMesh::load(l.venue.file(&tide_core::asset_dir(), "nav"), &l.world)?;
    let mut pilots = (0..10)
        .map(|i| {
            Ok((
                Connection::connect(addr, &format!("Pilot{i}"), l)?,
                Pilot::default(),
                Ledger::default(),
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let start = Instant::now();
    let mut clock = tokio::time::interval(Duration::from_secs_f64(1. / hz as f64));
    clock.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut resumed = false;
    let mut max_secs = 30.;
    let mut completed = None;
    loop {
        clock.tick().await;
        ensure!(
            start.elapsed().as_secs_f32() < max_secs,
            "Session timed out"
        );
        for (c, p, ledger) in &mut pilots {
            let cmd = if let (Some(id), Some(f)) = (c.id, c.frame.as_ref()) {
                let r = c.rules;
                max_secs = 30. + rounds(r) as f32 * (r.live + r.buy + r.fuse + r.intermission + 1.);
                c.conditions = match id {
                    3 | 7 => Conditions {
                        loss_every: 7,
                        delay_ms: 115,
                    },
                    4 | 9 => Conditions {
                        loss_every: 11,
                        delay_ms: 65,
                    },
                    5 => Conditions {
                        loss_every: 17,
                        delay_ms: 35,
                    },
                    _ => Conditions::default(),
                };
                // Resume the same person between the last score update
                // of the first half and the first buy of the second.
                if id == 9
                    && !resumed
                    && f.status.round == u16::from(r.half)
                    && f.status.phase == Phase::End
                    && f.status.remaining < r.intermission * 0.55
                {
                    c.reconnect();
                    resumed = true;
                    Command::default()
                } else {
                    p.input(id, l, &nav, f, r)
                }
            } else {
                Command::default()
            };
            c.update(l, cmd)?;
            ledger.observe(c, c.id == Some(0))?;
        }
        if pilots.iter().all(|(_, _, m)| m.end.is_some())
            && completed.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(450)
        {
            break;
        }
    }
    ensure!(resumed, "Missing reconnect");
    let mut clients = vec![];
    for (c, _, m) in &pilots {
        let id = c.id.context("Disconnected player")?;
        ensure!(
            m.score == pilots[0].2.score && c.unacked() == 0,
            "Client score or reliable backlog"
        );
        ensure!(
            c.conditions.loss_every == 0 || c.stats.missing > 0,
            "Missing impairment"
        );
        ensure!(
            c.reconnects == u32::from(id == 9),
            "Unexpected disconnection on {id}"
        );
        clients.push(json!({"slot":id,"ping_ms":c.stats.ping_ms,"jitter_ms":c.stats.jitter_ms,
         "snapshots":c.snap_count,"missing_since_join":c.stats.missing,"last_tick":m.end,
         "corrections":c.corrections,"reconnects":c.reconnects,"chat":m.heard,"loss_every":c.conditions.loss_every,
         "delay_ms":c.conditions.delay_ms,"pending":c.unacked(),"swapped":m.swapped,"armor":m.paid}));
    }
    println!(
        "{}",
        json!({"clients":clients,"rounds":pilots[0].2.score,"seconds":start.elapsed().as_secs_f32(),"hz":hz})
    );
    Ok(())
}

pub fn review(l: &Level, path: &Path) -> Result<()> {
    let mut reader = replay::Reader::open(path, l)?;
    let rules = reader.rules;
    let mut stages = vec![];
    let mut finished = false;
    let mut plants = 0;
    let mut defuses = 0;
    let mut last_tick = 0;
    let mut shots = 0;
    for i in 0..reader.count() {
        let sample = reader.at(i)?;
        let s = sample.frame.status;
        ensure!(sample.frame.tick > last_tick, "Nonmonotonic replay");
        last_tick = sample.frame.tick;
        for event in sample.events {
            match event {
                Event::Plant { .. } => plants += 1,
                Event::Defuse { .. } => defuses += 1,
                Event::Shot { .. } => shots += 1,
                _ => {}
            }
        }
        if s.phase == Phase::End && stages.len() < s.round as usize {
            check_score(s, rules)?;
            stages
                .push(json!({"round":s.round,"attack":s.attack,"score":s.score,"reason":s.reason}));
        } else if s.phase == Phase::Final {
            ensure!(s.victor == Some(0) && i + 1 == reader.count());
            finished = true;
        }
    }
    let expected_defuses = (1..rounds(rules))
        .filter(|&idx| expected(idx, rules).1 == Reason::Disarmed)
        .count();
    ensure!(
        finished
            && shots > 10
            && stages.len() == rounds(rules) as usize
            && plants + 1 == rounds(rules)
            && defuses == expected_defuses,
        "Incomplete events"
    );
    println!(
        "{}",
        json!({"rounds":stages,"frames":reader.count(),"last_tick":last_tick,
             "plants":plants,"defuses":defuses,"shots":shots,"victor":0})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_objectives_reachable_with_only_movement_commands() -> Result<()> {
        let root = Path::new("../assets");
        for venue in bw_shared::Venue::ALL {
            exercise(root, venue).with_context(|| venue.title())?;
        }
        Ok(())
    }

    fn exercise(root: &Path, venue: bw_shared::Venue) -> Result<()> {
        let l = Level::load_at(root, venue)?;
        let nav = NavMesh::load(venue.file(root, "nav"), &l.world)?;
        for hz in [64, 128] {
            let r = Rules {
                hz,
                buy: 0.25,
                live: 18.,
                fuse: 6.,
                intermission: 0.25,
                half: 2,
                plant: 1.,
                disarm: 2.,
                ..Default::default()
            };
            let mut game = bw_shared::arena::Arena::new(&l, r);
            let mut pilots = [Pilot::default(), Pilot::default()];
            let mut checked = 0;
            for _ in 0..(hz as u32 * 100) {
                let mut cmds = [Command::default(); 10];
                for (i, p) in pilots.iter_mut().enumerate() {
                    cmds[i * 5] = p.input(i * 5, &l, &nav, &game.frame, r)
                }
                game.step(&l, cmds, [0; 10]);
                let s = game.frame.status;
                if s.phase == Phase::End && s.round > checked {
                    check_score(s, r).with_context(|| {
                        format!(
                            "{hz} Hz: {:?} {:?}, device {:?}",
                            game.frame.players[0].body.feet,
                            game.frame.players[5].body.feet,
                            s.device
                        )
                    })?;
                    checked = s.round;
                }
                if s.phase == Phase::Final {
                    break;
                }
            }
            ensure!(checked == 4 && game.frame.status.phase == Phase::Final);
        }
        Ok(())
    }
}
