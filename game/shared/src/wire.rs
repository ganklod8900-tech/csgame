//! Compact observer-specific state. Only the owner receives full inventory,
//! economy, velocity and prediction timers. Unseen enemies have no transform.
use super::*;
use crate::arena::{Frame, PLAYERS, Purchase};
use bw_modes::{Mode, Rules, Status};
use tide_net::{Delta, Reliable};
pub const VERSION: u32 = 8;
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
        reliable: Option<Reliable<Action>>,
        cmds: Vec<Command>,
    },
    Bye {
        token: u128,
    },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Action {
    Buy(Purchase),
    Say(String),
    Report { target: u8, reason: String },
    SwitchTeam,
    Rematch,
}
impl Action {
    pub fn valid(&self) -> bool {
        match self {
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
        reliable: Option<Reliable<Notice>>,
        update: Delta,
        sounds: Vec<Event>,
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
    pub dead: u8,
}
const VISIBLE: u8 = 1;
const CROUCH: u8 = 2;
const GROUND: u8 = 4;
const BOT: u8 = 8;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub tick: u32,
    pub status: Status,
    pub me: Player,
    pub actors: [Remote; PLAYERS],
    pub objects: Objects,
}
impl Snapshot {
    pub fn capture(frame: &Frame, l: &Level, mode: Mode, observer: usize) -> Self {
        let me = &frame.players[observer];
        let actors = std::array::from_fn(|i| {
            let p = &frame.players[i];
            let ally = i == observer || me.side == p.side && mode != Mode::Deathmatch;
            let seen = ally || me.alive() && frame.visible(l, observer, i);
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
                reload: if seen { (kit.reload * 90.) as u8 } else { 0 },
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
        Self {
            tick: frame.tick,
            status,
            me: me.clone(),
            actors,
            objects: frame.objects.clone(),
        }
    }
    pub fn validate(&self, id: u8, catalog: &Catalog) -> bool {
        self.me.valid_for(id, catalog)
            && validation::status(&self.status)
            && self.objects.valid()
            && self.actors.iter().all(|p| {
                p.flags & !(VISIBLE | CROUCH | GROUND | BOT) == 0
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
            p.kit.reload = g.reload as f32 / 90.;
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
