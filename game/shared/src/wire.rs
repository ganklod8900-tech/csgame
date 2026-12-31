//! Compact observer-specific state. Only the owner receives full inventory,
//! economy, velocity and prediction timers. Unseen enemies have no transform.
mod commands;
use super::*;
use crate::arena::{Frame, PLAYERS, Purchase};
use bw_modes::{Mode, Rules, Status};
pub use commands::CommandBatch;
use tide_net::{Delta, Reliable};
pub const VERSION: u32 = 13;
pub const ACTIONS: usize = 4;
pub const NOTICES: usize = 12;
pub const DISCOVERY_BYTES: usize = 448;
pub const PORT: u16 = 29370;
pub fn content_id(level: &Level) -> u32 {
    let bytes = serde_json::to_vec(&(&level.world.map, &level.catalog.0, level.boxes))
        .expect("finite game data");
    tide_net::fingerprint(&bytes)
}
fn displayable(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'|'\u{feff}'|'\u{2028}'|'\u{2029}')
}
pub fn clean(s: &str, len: usize) -> String {
    s.trim()
        .chars()
        .filter(|&c| displayable(c))
        .take(len)
        .collect::<String>()
        .trim()
        .to_owned()
}
pub fn is_clean(s: &str, len: usize) -> bool {
    s.len() <= len * 4
        && s.trim() == s
        && s.chars()
            .enumerate()
            .all(|(i, c)| i < len && displayable(c))
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Request {
    Probe {
        nonce: u64,
        padding: Vec<u8>,
    },
    Join {
        version: u32,
        content: u32,
        name: String,
        nonce: u64,
        resume: u128,
        proof: u64,
    },
    Input {
        token: u128,
        clock: u32,
        baseline: u32,
        echo: u32,
        ack: u32,
        reliable: Vec<Reliable<Action>>,
        cmds: CommandBatch,
    },
    Bye {
        token: u128,
    },
    // Slot is only a precondition to discard in-flight speech after a
    // team change. The server derives both identity and recipients itself.
    Voice {
        token: u128,
        expected_slot: u8,
        seq: u32,
        block: tide_voice::Block,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Action {
    Buy(Purchase),
    Say(String),
    Report { target: u8, reason: String },
    SwitchTeam,
    Rematch,
    Mark(callouts::Request),
}
impl Action {
    pub fn valid(&self) -> bool {
        match self {
            Self::Mark(m) => m.slot < PLAYERS as u8 && m.round != 0,
            Self::Say(t) => !t.trim().is_empty() && t.len() <= 300,
            Self::Report { target, reason } => *target < 10 && reason.len() <= 180,
            _ => true,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Notice {
    Line { from: Option<u8>, text: String },
    Event(Event),
    Purchase { ok: bool },
    Roster(Box<[String; 10]>),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    pub mode: Mode,
    pub hz: u16,
    pub humans: u8,
    pub capacity: u8,
    pub version: u32,
    pub map: String,
    pub content: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Answer {
    Info {
        nonce: u64,
        info: ServerInfo,
    },
    Challenge {
        nonce: u64,
        proof: u64,
    },
    Reject {
        nonce: u64,
        reason: String,
    },
    Welcome {
        nonce: u64,
        token: u128,
        id: u8,
        rules: Rules,
        names: [String; 10],
        tick: u32,
    },
    Snapshot {
        token: u128,
        packet: u32,
        clock: u32,
        tick: u32,
        cmd_ack: u32,
        ack: u32,
        tick_us: u32,
        waiting_for: u8,
        marks: callouts::SquadMarks,
        reliable: Vec<Reliable<Notice>>,
        update: Delta,
        sounds: Vec<Event>,
    },
    Voice {
        token: u128,
        packet: tide_voice::Packet,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Remote {
    pub flags: u8,
    pub hp: u8,
    pub armor: u8,
    pub kills: u16,
    pub deaths: u16,
    pub points: u16,
    pub credits: u16,
    pub position: [i16; 3],
    pub velocity: [i16; 3],
    pub angles: [i16; 2],
    pub kind: Kind,
    pub since: u8,
    pub reload: u8,
    pub draw: u8,
    pub hurt: u8,
    pub ammo: u8,
    pub reserve: u16,
    pub dead: u8,
}
const VISIBLE: u8 = 1;
const CROUCH: u8 = 2;
const GROUND: u8 = 4;
const BOT: u8 = 8;
const EMPTY: u8 = 16;
const ZOOM: u8 = 32;
const CAMERA: u8 = 64;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot<Owner = Player, WorldState = Objects> {
    pub tick: u32,
    pub status: Status,
    pub me: Owner,
    pub actors: [Remote; PLAYERS],
    pub objects: WorldState,
}
impl Frame {
    /// Keep distant events off the wire. A player heard through a wall can be
    /// localized coarsely, but the packet carries no exact transform or aim.
    pub fn spatial_event(
        &self,
        l: &Level,
        mode: Mode,
        eye: usize,
        mut event: Event,
    ) -> Option<Event> {
        let ear = self.players[eye].body.eye();
        let approx = |pos: Vec3| (pos * 0.5).round() * 2.;
        let hidden = |source: u8| !self.can_see(l, mode, eye, source as usize);
        if matches!(event,Event::Reload{pos,..} if pos.distance(ear)>=13.) {
            return None;
        }
        match &mut event {
            Event::Step { source, pos, .. } | Event::Reload { source, pos } => {
                if pos.distance(ear) >= 19. {
                    return None;
                }
                if hidden(*source) {
                    *pos = approx(*pos);
                }
            }
            Event::Shot {
                source, pos, dir, ..
            } => {
                if pos.distance(ear) >= 48. {
                    return None;
                }
                if hidden(*source) {
                    *pos = approx(*pos);
                    *dir = Vec3::ZERO;
                }
            }
            Event::Impact { point, normal, .. } => {
                if point.distance(ear) >= 30. {
                    return None;
                }
                if !l.world.clear(ear, *point + *normal * 0.01) {
                    *point = approx(*point);
                    *normal = Vec3::ZERO;
                }
            }
            Event::Burst { pos, .. } | Event::Break { pos } => {
                if pos.distance(ear) >= 56. {
                    return None;
                }
            }
            _ => return None,
        }
        Some(event)
    }
}
impl Snapshot {
    pub fn capture(frame: &Frame, l: &Level, mode: Mode, observer: usize) -> Self {
        let view = Self::view(frame, l, mode, observer);
        Self {
            tick: view.tick,
            status: view.status,
            me: view.me.clone(),
            actors: view.actors,
            objects: view.objects.clone(),
        }
    }

    /// For synchronous encoding, borrow the player's name and the world's
    /// dynamic arrays. Visibility filters and field order are shared with the
    /// owned snapshot used by the receiver.
    pub fn view<'a>(
        frame: &'a Frame,
        l: &Level,
        mode: Mode,
        observer: usize,
    ) -> Snapshot<&'a Player, &'a Objects> {
        let me = &frame.players[observer];
        let eye = frame.camera(mode, observer);
        let actors = std::array::from_fn(|i| {
            let p = &frame.players[i];
            let ally = frame.allied(mode, observer, i);
            let seen = frame.can_see(l, mode, eye, i);
            let kit = p.kit;
            let quant = |pos: Vec3, scale: f32| {
                pos.to_array()
                    .map(|x| if seen { (x * scale).round() as i16 } else { 0 })
            };
            Remote {
                flags: if seen {
                    VISIBLE
                        | ((p.body.crouched as u8) * CROUCH)
                        | ((p.body.grounded as u8) * GROUND)
                        | (u8::from(kit.reload > 0. && kit.gun().ammo == 0) * EMPTY)
                        | (u8::from(kit.zoom) * ZOOM)
                        | (u8::from(i == eye) * CAMERA)
                } else {
                    0
                } | ((p.bot as u8) * BOT),
                hp: if ally {
                    p.hp
                } else {
                    u8::from(p.alive()) * 100
                },
                armor: if ally { p.armor } else { 0 },
                kills: p.kills,
                deaths: p.deaths,
                points: p.points,
                credits: if ally { p.credits } else { 0 },
                position: quant(p.body.feet, 256.),
                velocity: quant(p.body.velocity, 128.),
                angles: if seen {
                    [(p.look.yaw * 10000.) as i16, (p.look.pitch * 10000.) as i16]
                } else {
                    [0, 0]
                },
                kind: if seen { kit.kind() } else { Kind::Pistol },
                since: if seen {
                    (kit.since_fire * 100.) as u8
                } else {
                    255
                },
                reload: if seen { (kit.reload * 50.) as u8 } else { 0 },
                draw: if seen { (kit.draw * 255.) as u8 } else { 0 },
                hurt: if seen { (p.hurt * 255.) as u8 } else { 0 },
                ammo: if i == eye && i != observer {
                    kit.gun().ammo
                } else {
                    0
                },
                reserve: if i == eye && i != observer {
                    kit.gun().reserve
                } else {
                    0
                },
                dead: if seen { (p.dead_time * 50.) as u8 } else { 0 },
            }
        });
        let mut status = frame.status;
        if status
            .actor
            .is_some_and(|id| id as usize != observer && (id / 5) != me.side)
        {
            status.actor = None;
            status.progress = 0.
        }
        Snapshot {
            tick: frame.tick,
            status,
            me,
            actors,
            objects: &frame.objects,
        }
    }
    pub fn validate(&self, id: u8, catalog: &Catalog) -> bool {
        self.me.valid_for(id, catalog)
            && validation::status(&self.status)
            && self.objects.valid()
            && self.actors.iter().all(|p| {
                p.flags & !(VISIBLE | CROUCH | GROUND | BOT | EMPTY | ZOOM | CAMERA) == 0
                    && p.ammo <= catalog[p.kind].clip
                    && p.reserve <= catalog[p.kind].reserve
                    && p.hp <= 100
                    && p.armor <= 100
                    && p.credits <= 16000
                    && p.angles[0].unsigned_abs() <= 31500
                    && p.angles[1].unsigned_abs() <= 15500
            })
            && self.actors[id as usize].flags & VISIBLE != 0
    }
    pub fn materialize(&self, l: &Level, names: &[String; 10]) -> (Frame, [bool; 10]) {
        let seen = self.actors.each_ref().map(|r| r.flags & VISIBLE != 0);
        let players = std::array::from_fn(|i| {
            if i == self.me.id as usize {
                return self.me.clone();
            }
            let g = &self.actors[i];
            let mut p = Player::new(l, i as u8, (i / 5) as u8, false);
            p.name = names[i].clone();
            p.bot = g.flags & BOT != 0;
            p.hp = g.hp;
            p.armor = g.armor;
            p.credits = g.credits;
            p.kills = g.kills;
            p.deaths = g.deaths;
            p.points = g.points;
            p.body.feet = Vec3::from(g.position.map(|x| x as f32 / 256.));
            p.body.velocity = Vec3::from(g.velocity.map(|x| x as f32 / 128.));
            p.body.crouched = g.flags & CROUCH != 0;
            p.body.grounded = g.flags & GROUND != 0;
            p.look = Look {
                yaw: g.angles[0] as f32 / 10000.,
                pitch: g.angles[1] as f32 / 10000.,
            };
            p.kit.give(&l.catalog[g.kind]);
            p.kit.slot = g.kind.slot() as u8;
            p.kit.since_fire = g.since as f32 / 100.;
            p.kit.reload = g.reload as f32 / 50.;
            p.kit.draw = g.draw as f32 / 255.;
            p.kit.zoom = g.flags & ZOOM != 0;
            p.hurt = g.hurt as f32 / 255.;
            let gun = p.kit.slots[p.kit.slot as usize].as_mut().unwrap();
            if g.flags & EMPTY != 0 {
                gun.ammo = 0;
            }
            if g.flags & CAMERA != 0 {
                gun.ammo = g.ammo;
                gun.reserve = g.reserve;
            }
            p.dead_time = g.dead as f32 / 50.;
            p
        });
        (
            Frame {
                tick: self.tick,
                status: self.status,
                players,
                objects: self.objects.clone(),
            },
            seen,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn borrowed_and_owned_snapshots_are_interoperable() {
        for venue in [Venue::Caldera, Venue::Fjell] {
            let level = Level::load_at(Path::new("../../assets"), venue).unwrap();
            let mut arena = arena::Arena::new(&level, Rules::default());
            arena.frame.players[2].name = "Vega / 02".into();
            arena.frame.objects.smoke.push(Cloud::open(Vec3::ZERO));
            for mode in [Mode::Relay, Mode::Deathmatch, Mode::TeamDeathmatch] {
                for id in 0..PLAYERS {
                    let view = Snapshot::view(&arena.frame, &level, mode, id);
                    assert!(std::ptr::eq(view.me, &arena.frame.players[id]));
                    assert!(std::ptr::eq(view.objects, &arena.frame.objects));
                    let bytes = tide_net::pack(&view).unwrap();
                    let own = Snapshot::capture(&arena.frame, &level, mode, id);
                    assert_eq!(bytes, tide_net::pack(&own).unwrap());
                    let decoded: Snapshot = tide_net::unpack(&bytes).unwrap();
                    assert_eq!(decoded.me.name, own.me.name);
                    assert_eq!(decoded.objects.smoke.len(), 1);
                    assert_eq!(tide_net::pack(&decoded).unwrap(), bytes);
                }
            }
        }
    }
    #[test]
    fn invalid_snapshots_are_rejected_before_prediction() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let a = arena::Arena::new(&l, Rules::default());
        let s = Snapshot::capture(&a.frame, &l, Mode::Relay, 0);
        assert!(s.validate(0, &l.catalog));
        assert!(!s.validate(10, &l.catalog));
        let mut bad = s.clone();
        bad.me.kit.slot = 255;
        assert!(!bad.validate(0, &l.catalog));
        let mut bad = s.clone();
        bad.me.kit.slots[1].as_mut().unwrap().ammo = 255;
        assert!(!bad.validate(0, &l.catalog));
        let mut bad = s.clone();
        bad.status.actor = Some(10);
        assert!(!bad.validate(0, &l.catalog));
        let mut bad = s.clone();
        bad.me.look.pitch = f32::NAN;
        assert!(!bad.validate(0, &l.catalog));
        assert!(
            !Event::Plant {
                pos: Vec3::splat(f32::INFINITY)
            }
            .valid()
        );
    }
    #[test]
    fn dead_player_watches_teammate_without_receiving_other_angles() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let mut a = arena::Arena::new(&l, Rules::default());
        a.frame.players[0].hp = 0;
        a.frame.players[1].body.feet = Vec3::new(0., 0., 18.);
        a.frame.players[5].body.feet = Vec3::new(0., 0., 16.);
        let p = &mut a.frame.players[1];
        p.kit.slots[1].as_mut().unwrap().ammo = 3;
        p.kit.reload = 1.8;
        p.hurt = 0.2;
        let s = Snapshot::capture(&a.frame, &l, Mode::Relay, 0);
        assert!(s.validate(0, &l.catalog));
        assert_ne!(s.actors[5].flags & VISIBLE, 0);
        assert_eq!(s.actors[5].ammo, 0);
        assert_eq!(s.actors[5].credits, 0);
        let (f, _) = s.materialize(&l, &a.frame.players.each_ref().map(|p| p.name.clone()));
        let eye = f.camera(Mode::Relay, 0);
        assert_eq!(eye, 1);
        assert_eq!(f.players[eye].kit.gun().ammo, 3);
        assert!(f.players[eye].hurt > 0.19);
        assert!((f.players[eye].kit.reload - 1.8).abs() < 0.025);
        let s = Snapshot::capture(&a.frame, &l, Mode::Deathmatch, 0);
        assert_eq!(s.actors[5].flags & VISIBLE, 0);
        assert_eq!(s.actors[1].flags & VISIBLE, 0);
        assert_eq!(a.frame.camera(Mode::Deathmatch, 0), 0);
    }
    #[test]
    fn hearing_behind_cover_does_not_reveal_weapon_aim() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let mut a = arena::Arena::new(&l, Rules::default());
        let f = &mut a.frame;
        f.players[0].body.feet = Vec3::new(1., 0., 9.);
        f.players[5].body.feet = Vec3::new(1.23, 0., 3.);
        let pos = f.players[5].body.eye();
        let shot = Event::Shot {
            source: 5,
            kind: Kind::Rifle,
            pos,
            dir: Vec3::Z,
        };
        let Some(Event::Shot {
            pos: reported, dir, ..
        }) = f.spatial_event(&l, Mode::Relay, 0, shot)
        else {
            panic!("lost nearby shot")
        };
        assert!(reported.distance(pos) < 1.74 && reported != pos);
        assert_eq!(dir, Vec3::ZERO);
        f.players[0].body.feet = Vec3::new(1., 0., 4.);
        assert!(matches!(
            f.spatial_event(&l, Mode::Relay, 0, shot),
            Some(Event::Shot { dir: Vec3::Z, .. })
        ));
        f.players[0].body.feet = Vec3::new(1., 0., 24.);
        assert!(
            f.spatial_event(&l, Mode::Relay, 0, Event::Reload { source: 5, pos })
                .is_none()
        );
    }
    #[test]
    fn interest_and_size() {
        let l = Level::load(Path::new("../../assets")).unwrap();
        let mut a = arena::Arena::new(&l, Rules::default());
        let s = Snapshot::capture(&a.frame, &l, Mode::Relay, 0);
        assert_eq!(s.actors[5].flags & VISIBLE, 0);
        assert_eq!(s.actors[5].position, [0; 3]);
        let bytes = tide_net::pack(&s).unwrap();
        assert!(bytes.len() < 900);
        a.step(&l, [Command::default(); 10], [0; 10]);
        let next = tide_net::pack(&Snapshot::capture(&a.frame, &l, Mode::Relay, 0)).unwrap();
        let diff = Delta::encode(&next, Some((1, &bytes))).unwrap();
        assert!(diff.data.len() < bytes.len() / 2);
        assert_eq!(diff.decode(Some(&bytes)).unwrap(), next);
    }
}
