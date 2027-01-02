//! Authoritative simulation. The same code drives an offline server and a UDP host.
use super::*;
use bw_modes::{Change, Interaction, Mode, Phase, Reason, Rules, Status};
use std::collections::VecDeque;

pub const PLAYERS: usize = 10;
pub const BLAST_RADIUS: f32 = 6.;
pub const ABSORB_PERCENT: u16 = 27;
pub const CALLSIGNS: [&str; PLAYERS] = [
    "Mako", "Vega", "Ibis", "Reef", "Ash", "Cedar", "Oriel", "Kite", "Flint", "Nova",
];
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Purchase {
    Weapon(Kind),
    Plate,
    Tool,
}
/// Computed from the local snapshot for feedback and recomputed by the
/// authority on every request. Prices and decisions never cross the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyError {
    Closed,
    Unavailable,
    DefenseOnly,
    Owned,
    Short(u16),
}
impl Purchase {
    pub fn cost(self, c: &Catalog, mode: Mode) -> u16 {
        if mode == Mode::Relay {
            self.price(c)
        } else {
            0
        }
    }

    pub fn price(self, c: &Catalog) -> u16 {
        match self {
            Self::Weapon(w) => c[w].price,
            Self::Plate => 650,
            Self::Tool => 380,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub tick: u32,
    pub status: Status,
    pub players: [Player; PLAYERS],
    pub objects: Objects,
}
impl Frame {
    /// Live and replay clients must choose the same camera as the host for
    /// interest management. In a respawn mode the camera stays with its owner.
    pub fn camera(&self, mode: Mode, observer: usize) -> usize {
        let me = &self.players[observer];
        if mode == Mode::Relay
            && !me.alive()
            && let Some(i) = self
                .players
                .iter()
                .position(|p| p.side == me.side && p.alive())
        {
            return i;
        }
        observer
    }
    pub fn allied(&self, mode: Mode, observer: usize, other: usize) -> bool {
        observer == other
            || mode != Mode::Deathmatch && self.players[observer].side == self.players[other].side
    }
    pub fn can_see(&self, l: &Level, mode: Mode, eye: usize, other: usize) -> bool {
        self.allied(mode, eye, other) || self.players[eye].alive() && self.visible(l, eye, other)
    }
    /// A tie at the top is a draw, independent of points/ordering in the UI.
    pub fn solo_winner(&self) -> Option<&Player> {
        let highest = self.players.iter().map(|p| p.kills).max()?;
        let mut players = self.players.iter().filter(|p| p.kills == highest);
        let first = players.next()?;
        players.next().is_none().then_some(first)
    }
    pub fn can_shop(&self, id: usize, mode: Mode) -> bool {
        self.players.get(id).is_some_and(|p| {
            p.alive()
                && (self.status.phase == Phase::Buy
                    || mode != Mode::Relay && self.status.phase == Phase::Live)
        })
    }
    pub fn quote(
        &self,
        c: &Catalog,
        id: usize,
        mode: Mode,
        item: Purchase,
    ) -> Result<u16, BuyError> {
        if !self.can_shop(id, mode) {
            return Err(BuyError::Closed);
        }
        let p = &self.players[id];
        let owned = match item {
            Purchase::Weapon(Kind::Blade) => return Err(BuyError::Unavailable),
            Purchase::Weapon(w) => p.kit.slots[w.slot()].is_some_and(|g| g.kind == w),
            Purchase::Plate => p.armor == 100,
            Purchase::Tool if mode != Mode::Relay => return Err(BuyError::Unavailable),
            Purchase::Tool if p.side == self.status.attack => return Err(BuyError::DefenseOnly),
            Purchase::Tool => p.tool,
        };
        if owned {
            return Err(BuyError::Owned);
        }
        let price = item.cost(c, mode);
        if price > p.credits {
            return Err(BuyError::Short(price - p.credits));
        }
        Ok(price)
    }
    pub fn can_interact(&self, l: &Level, id: usize) -> bool {
        let p = &self.players[id];
        if !p.alive() || !p.body.grounded || p.side != self.status.plant_side() {
            return false;
        }
        match self.status.phase {
            Phase::Live => l.world.map.sites.iter().any(|s| s.contains(p.body.feet)),
            Phase::Armed => self.status.device.is_some_and(|v| {
                v.distance(p.body.feet) < 1.96 && l.world.clear(p.body.eye(), v + Vec3::Y * 0.22)
            }),
            _ => false,
        }
    }
    pub fn visible(&self, l: &Level, observer: usize, other: usize) -> bool {
        let me = &self.players[observer];
        let target = &self.players[other];
        let from = me.body.eye();
        let to = target.body.eye();
        if self.objects.smoke.iter().any(|s| s.blocks(from, to)) {
            return false;
        }
        let right = (to - from).cross(Vec3::Y).normalize_or_zero() * 0.27;
        l.world.any_clear(
            from,
            [
                to,
                to - Vec3::Y * 0.58,
                to - Vec3::Y * 0.47 + right,
                to - Vec3::Y * 0.47 - right,
                target.body.feet + Vec3::Y * 0.2,
            ],
        )
    }
}
pub struct Arena {
    pub rules: Rules,
    pub frame: Frame,
    pub events: Vec<Event>,
    pub(crate) marks: [Option<callouts::Mark>; PLAYERS],
    history: VecDeque<[Option<Target>; PLAYERS]>,
    pub match_seed: u32,
    pub enabled: [bool; PLAYERS],
    pub(crate) deployments: Vec<(Body, Look)>,
}
pub fn predict(
    player: &mut Player,
    l: &Level,
    rules: Rules,
    status: &Status,
    mut input: Command,
    tick: u32,
) -> Option<Fire> {
    if !player.alive() || !input.valid() {
        return None;
    }
    if status.phase == Phase::Buy {
        input.motion = Motion::default();
        input.trigger.fire = false;
        input.trigger.zoom = false;
    } else if !status.fighting() {
        player.look = input.look;
        return None;
    }
    if status.actor == Some(player.id) && input.interact {
        input.motion = Motion::default();
        input.trigger = Trigger::default();
    }
    player.simulate_scaled(l, input, rules.dt(), tick, rules.speed)
}
impl Arena {
    pub fn new(l: &Level, rules: Rules) -> Self {
        let players = std::array::from_fn(|i| {
            let mut p = Player::new(l, i as u8, (i / 5) as u8, rules.mode != Mode::Relay);
            p.bot = true;
            p.name = CALLSIGNS[i].into();
            p
        });
        let status = Status::start(rules);
        let mut a = Self {
            rules,
            frame: Frame {
                tick: 0,
                status,
                players,
                objects: Default::default(),
            },
            events: Vec::with_capacity(32),
            marks: [None; PLAYERS],
            history: VecDeque::with_capacity(34),
            match_seed: 91347,
            enabled: [true; 10],
            deployments: Vec::new(),
        };
        if rules.mode == Mode::Deathmatch {
            a.scatter(l);
        }
        if rules.mode == Mode::Training {
            for i in 1..10 {
                a.set_enabled(i, false)
            }
        }
        a
    }
    pub fn set_enabled(&mut self, id: usize, active: bool) {
        if self.enabled[id] == active {
            return;
        }
        self.enabled[id] = active;
        self.marks[id] = None;
        if !active {
            let p = &mut self.frame.players[id];
            p.name.clear();
            p.kills = 0;
            p.deaths = 0;
            p.points = 0;
            if self.rules.mode == Mode::Deathmatch {
                self.refresh_leaders();
            }
        }
        let spawn =
            active && (self.rules.mode != Mode::Relay || self.frame.status.phase == Phase::Buy);
        self.frame.players[id].hp = if spawn { 100 } else { 0 };
        self.frame.players[id].dead_time = if spawn { 0. } else { 5. };
    }
    /// Activating a vacant relay slot during combat waits for the next round.
    /// Resuming a connected slot never resets money, damage or inventory.
    pub fn occupy(&mut self, l: &Level, id: usize, name: String) {
        self.marks[id] = None;
        if !self.enabled[id] {
            let side = (id / 5) as u8;
            let mut p = Player::new(l, id as u8, side, self.rules.mode != Mode::Relay);
            (p.body, p.look) = if self.rules.mode == Mode::Deathmatch {
                self.reenter(l, id)
            } else {
                l.spawn(side ^ self.frame.status.attack, id % 5)
            };
            for frame in &mut self.history {
                frame[id] = None;
            }
            self.frame.players[id] = p;
            self.set_enabled(id, true);
        }
        let p = &mut self.frame.players[id];
        p.bot = false;
        p.name = name;
    }
    pub fn change_squad(&mut self, l: &Level, id: usize, other: usize) -> bool {
        if self.rules.mode == Mode::Deathmatch
            || self.frame.status.phase != Phase::Buy
            || id >= 10
            || other >= 10
            || id / 5 == other / 5
            || !self.enabled[id]
            || self.frame.players[id].bot
            || !self.frame.players[other].bot
        {
            return false;
        }
        self.marks[id] = None;
        self.marks[other] = None;
        self.frame.players.swap(id, other);
        self.enabled.swap(id, other);
        for index in [id, other] {
            let p = &mut self.frame.players[index];
            p.id = index as u8;
            p.side = (index / 5) as u8;
            (p.body, p.look) = l.spawn(p.side ^ self.frame.status.attack, index % 5);
            if p.tool && p.side == self.frame.status.attack {
                p.tool = false;
                p.credits = p
                    .credits
                    .saturating_add(Purchase::Tool.price(&l.catalog))
                    .min(16000);
            }
        }
        self.history.clear();
        true
    }
    pub fn buy(&mut self, l: &Level, id: usize, purchase: Purchase) -> bool {
        let Ok(price) = self.frame.quote(&l.catalog, id, self.rules.mode, purchase) else {
            return false;
        };
        let p = &mut self.frame.players[id];
        match purchase {
            Purchase::Weapon(w) => {
                let slot = w.slot();
                p.kit.give(&l.catalog[w]);
                p.kit.switch(slot as u8);
                p.kit.draw = 0.32;
                p.kit.reload = 0.;
                p.kit.since_fire = 3.;
            }
            Purchase::Plate => p.armor = 100,
            Purchase::Tool => p.tool = true,
        }
        p.credits -= price;
        true
    }
    fn reset(&mut self, l: &Level, swapped: bool) {
        self.history.clear();
        self.frame.objects = Default::default();
        for (i, p) in self.frame.players.iter_mut().enumerate() {
            if !self.enabled[i] {
                p.hp = 0;
                continue;
            }
            if swapped || !p.alive() {
                p.kit = Kit::new(&l.catalog, false);
                p.armor = 0;
                p.tool = false;
            } else {
                let prior = p.kit;
                let mut kit = Kit::new(&l.catalog, false);
                for item in prior.slots.iter().flatten() {
                    kit.give(&l.catalog[item.kind]);
                }
                if kit.slots[0].is_some() {
                    kit.slot = 0
                }
                p.kit = kit;
            }
            if swapped {
                p.credits = 900
            }
            (p.body, p.look) = l.spawn(p.side ^ self.frame.status.attack, i % 5);
            p.hp = 100;
            p.hurt = 0.;
            p.dead_time = 0.;
            p.footstep = 0.;
        }
    }
    fn refresh_leaders(&mut self) {
        let mut score = self.frame.players.each_ref().map(|p| p.kills);
        score.sort_unstable();
        self.frame.status.score = [score[9], score[8]];
    }
    fn wound(&mut self, source: u8, victim: u8, kind: Kind, zone: Zone, raw: u16) {
        let mode = self.rules.mode;
        let src = source as usize;
        let dst = victim as usize;
        let friendly = self.frame.players[src].side == self.frame.players[dst].side
            && mode != Mode::Deathmatch;
        if friendly && src != dst && !self.rules.friendly_fire {
            return;
        }
        let p = &mut self.frame.players[dst];
        if !p.alive() {
            return;
        }
        let absorbed = if zone == Zone::Legs || kind == Kind::Blade {
            0
        } else {
            (raw * ABSORB_PERCENT / 100).min(p.armor as u16)
        };
        p.armor -= absorbed as u8;
        let damage = (raw - absorbed).max(1);
        p.hp = p.hp.saturating_sub(damage.min(255) as u8);
        p.hurt = 0.36;
        let kill = p.hp == 0;
        self.events.push(Event::Hit {
            source,
            victim,
            zone,
            damage,
            kill,
        });
        if !kill {
            return;
        }
        p.deaths = p.deaths.saturating_add(1);
        p.dead_time = 0.;
        let attacker = &mut self.frame.players[src];
        if src != dst && !friendly {
            attacker.kills = attacker.kills.saturating_add(1);
            attacker.points =
                attacker
                    .points
                    .saturating_add(if zone == Zone::Head { 3 } else { 2 });
            attacker.credits =
                (attacker.credits + if kind == Kind::Blade { 900 } else { 300 }).min(16000);
            if mode == Mode::TeamDeathmatch {
                let counter = &mut self.frame.status.score[attacker.side as usize];
                *counter = counter.saturating_add(1)
            }
            if mode == Mode::Deathmatch {
                self.refresh_leaders();
            }
        } else if src != dst {
            attacker.credits = attacker.credits.saturating_sub(300)
        }
        self.events.push(Event::Kill {
            source,
            victim,
            kind,
            head: zone == Zone::Head,
        })
    }
    fn respawns(&mut self, l: &Level, inputs: &mut [Command; PLAYERS]) {
        for (i, cmd) in inputs.iter_mut().enumerate() {
            let p = &mut self.frame.players[i];
            if !self.enabled[i] || p.alive() {
                continue;
            }
            p.dead_time += self.rules.dt();
            if self.rules.mode != Mode::Relay
                && p.dead_time >= self.rules.respawn
                && self.frame.status.fighting()
            {
                let (body, look) = self.reenter(l, i);
                let p = &mut self.frame.players[i];
                p.body = body;
                p.look = look;
                p.hp = 100;
                p.armor = 100;
                p.hurt = 0.;
                p.footstep = 0.;
                p.dead_time = 0.;
                p.kit = Kit::new(&l.catalog, true);
                *cmd = Command::idle(look);
                for frame in &mut self.history {
                    frame[i] = None;
                }
            }
        }
    }
    fn interaction(&self, l: &Level, inputs: &[Command; 10]) -> Option<Interaction> {
        if self.rules.mode != Mode::Relay {
            return None;
        }
        let frame = &self.frame;
        let active = frame.status.actor;
        let id = (0..10)
            .filter(|&i| inputs[i].valid() && inputs[i].interact && frame.can_interact(l, i))
            .min_by_key(|&i| active != Some(i as u8))?;
        let p = &frame.players[id];
        let site = l
            .world
            .map
            .sites
            .iter()
            .position(|s| s.contains(p.body.feet))
            .unwrap_or(0);
        Some(Interaction {
            id: id as u8,
            position: p.body.feet,
            site: site as u8,
            tool: p.tool,
        })
    }
    /// `rewind` is computed from server-measured latency, never client-supplied hits.
    pub fn step(&mut self, l: &Level, mut inputs: [Command; 10], rewind: [u8; 10]) {
        self.events.clear();
        self.frame.tick = self.frame.tick.wrapping_add(1);
        self.respawns(l, &mut inputs);
        let mut shots = [None; 10];
        for (i, p) in self.frame.players.iter_mut().enumerate() {
            if !self.enabled[i] || !p.alive() {
                continue;
            }
            let was = p.kit.reload;
            let cmd = if inputs[i].valid() {
                inputs[i]
            } else {
                Command::idle(p.look)
            };
            let seed = self.match_seed ^ self.frame.tick ^ (i as u32 * 0x1393ad);
            shots[i] = predict(p, l, self.rules, &self.frame.status, cmd, seed);
            if p.kit.reload > was {
                self.events.push(Event::Reload {
                    source: p.id,
                    pos: p.body.eye(),
                })
            }
            if p.footstep >= 1.83 {
                p.footstep -= 1.83;
                self.events.push(Event::Step {
                    source: p.id,
                    pos: p.body.feet,
                    surface: p.body.surface,
                })
            }
        }
        // Resolve player overlap symmetrically, clipping both corrections against static geometry.
        for i in 0..PLAYERS {
            let (left, right) = self.frame.players.split_at_mut(i);
            let a = &mut right[0];
            if !a.alive() {
                continue;
            }
            for b in left.iter_mut().filter(|b| b.alive()) {
                let delta = a.body.feet - b.body.feet;
                if delta.y >= b.body.height() || -delta.y >= a.body.height() {
                    continue;
                }
                let flat = delta.with_y(0.);
                let gap = 0.595 - flat.length();
                if gap <= 0. {
                    continue;
                }
                let push = flat.try_normalize().unwrap_or(Vec3::X) * (gap * 0.51);
                for (p, offset) in [(&mut *a, push), (b, -push)] {
                    let contact = l.world.sweep(
                        p.body.feet,
                        bw_movement::RADIUS,
                        p.body.height(),
                        offset,
                        0.,
                    );
                    p.body.feet = contact.feet;
                }
            }
        }
        let max_rewind = self.rules.hz as usize / 5;
        if self.history.len() > max_rewind {
            self.history.pop_front();
        }
        self.history.push_back(std::array::from_fn(|i| {
            let p = &self.frame.players[i];
            p.alive().then(|| p.target())
        }));
        // Resolve same-tick discharges against a common history before applying damage.
        let mut wounds = Vec::new();
        for (i, shot) in shots.into_iter().enumerate() {
            let Some(fire) = shot else { continue };
            let past = &self.history
                [(self.history.len() - 1).saturating_sub((rewind[i] as usize).min(max_rewind))];
            let targets: Vec<_> = past
                .iter()
                .flatten()
                .filter(|t| t.id != i as u8)
                .copied()
                .collect();
            let origin = self.frame.players[i].body.eye();
            self.frame.objects.shoot(
                l,
                i as u8,
                fire,
                origin,
                &targets,
                &mut self.events,
                |id, z, n| wounds.push((i as u8, id, fire.kind, z, n)),
            );
        }
        self.frame
            .objects
            .step(&l.world, self.rules.dt(), &mut self.events, |g| {
                for p in &self.frame.players {
                    let center = p.body.feet + Vec3::Y;
                    let distance = g.pos.distance(center);
                    if p.alive() && distance < BLAST_RADIUS && l.world.clear(g.pos, center) {
                        let amount = (l.catalog[Kind::Frag].damage as f32
                            * (1. - distance / BLAST_RADIUS))
                            .ceil() as u16;
                        wounds.push((g.owner, p.id, g.kind, Zone::Body, amount));
                    }
                }
            });
        if self.frame.status.fighting() {
            for (src, dst, k, z, d) in wounds {
                self.wound(src, dst, k, z, d)
            }
        }
        let mut alive = [0u8; 2];
        for p in &self.frame.players {
            if p.alive() {
                alive[p.side as usize] += 1
            }
        }
        let candidate = self.interaction(l, &inputs);
        let change = self.frame.status.advance(self.rules, alive, candidate);
        match change {
            Some(Change::Planted(id)) => {
                self.events.push(Event::Plant {
                    pos: self.frame.status.device.unwrap(),
                });
                let p = &mut self.frame.players[id as usize];
                p.credits = (p.credits + 400).min(16000);
                p.points = p.points.saturating_add(2)
            }
            Some(Change::Won(side, reason)) => {
                if let Some(pos) = self.frame.status.device {
                    match reason {
                        Reason::Detonated => self.events.push(Event::Burst { pos, smoke: false }),
                        Reason::Disarmed => self.events.push(Event::Defuse { pos }),
                        _ => {}
                    }
                }
                for p in &mut self.frame.players {
                    let bonus = if p.side == side {
                        3200
                    } else {
                        1250 + self.frame.status.losses[p.side as usize] as u16 * 350
                    };
                    p.credits = (p.credits + bonus).min(16000);
                }
            }
            Some(Change::Reset { swapped }) => self.reset(l, swapped),
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn level() -> Level {
        Level::load(Path::new("../../assets")).unwrap()
    }
    #[test]
    fn late_join_and_squad_change_keep_the_right_body() {
        let l = level();
        let mut a = Arena::new(&l, Rules::default());
        a.set_enabled(0, false);
        a.set_enabled(5, false);
        a.occupy(&l, 5, "Ada".into());
        assert!(a.buy(&l, 5, Purchase::Tool));
        assert_eq!(a.frame.players[5].credits, 520);
        assert!(a.change_squad(&l, 5, 0));
        let p = &a.frame.players[0];
        assert_eq!(p.credits, 900);
        assert!(!p.tool && !p.bot && a.enabled[0] && !a.enabled[5]);
        assert_eq!(p.id, 0);
        assert_eq!(p.side, 0);
        assert_eq!(p.body.feet, l.spawn(0, 0).0.feet);
        a.frame.status.phase = Phase::Live;
        a.frame.players[0].hp = 42;
        a.frame.players[0].credits = 237;
        a.occupy(&l, 0, "Ada".into());
        assert_eq!(a.frame.players[0].hp, 42);
        assert_eq!(a.frame.players[0].credits, 237);
        assert!(!a.change_squad(&l, 0, 5));
        a.occupy(&l, 5, "Bo".into());
        assert!(!a.frame.players[5].alive());
        a.reset(&l, false);
        assert!(a.frame.players[5].alive());
        assert_eq!(a.frame.players[5].look.yaw, l.spawn(1, 0).1.yaw);
    }
    #[test]
    fn free_for_all_has_a_player_winner_and_allows_ties() {
        let l = level();
        let mut a = Arena::new(
            &l,
            Rules {
                mode: Mode::Deathmatch,
                limit: 1,
                ..Default::default()
            },
        );
        a.frame.status.phase = Phase::Live;
        a.wound(8, 7, Kind::Rifle, Zone::Head, 250);
        a.step(&l, [Command::default(); 10], [0; 10]);
        assert_eq!(a.frame.status.phase, Phase::Final);
        assert_eq!(a.frame.status.victor, None);
        assert_eq!(a.frame.solo_winner().unwrap().id, 8);
        a.frame.players[2].kills = 1;
        assert!(a.frame.solo_winner().is_none());
    }
    #[test]
    fn no_forged_action() {
        let l = level();
        let mut a = Arena::new(&l, Rules::default());
        let start = a.frame.players[0].body.feet;
        let mut input = [Command::default(); 10];
        input[0].motion.axis.x = f32::NAN;
        input[0].trigger.fire = true;
        a.step(&l, input, [255; 10]);
        assert_eq!(a.frame.players[0].body.feet, start);
        assert!(!a.buy(&l, 0, Purchase::Weapon(Kind::Rifle)));
        assert_eq!(a.frame.players[0].credits, 900);
        assert!(a.buy(&l, 0, Purchase::Plate));
        assert!(!a.buy(&l, 0, Purchase::Plate));
        assert_eq!(a.frame.players[0].credits, 250);
        a.frame.status.phase = Phase::Live;
        assert!(!a.buy(&l, 1, Purchase::Plate));
    }
    #[test]
    fn shop_is_authoritative_and_rechecks_every_quote() {
        let l = level();
        let mut a = Arena::new(&l, Rules::default());
        let quote = |a: &Arena, id, item| a.frame.quote(&l.catalog, id, a.rules.mode, item);
        let gun = Purchase::Weapon(Kind::Rifle);
        let tool = Purchase::Tool;
        assert_eq!(quote(&a, PLAYERS, gun), Err(BuyError::Closed));
        assert_eq!(quote(&a, 0, tool), Err(BuyError::DefenseOnly));
        assert_eq!(quote(&a, 5, tool), Ok(380));
        assert!(a.buy(&l, 5, tool));
        assert_eq!(quote(&a, 5, tool), Err(BuyError::Owned));
        assert_eq!(quote(&a, 5, Purchase::Plate), Err(BuyError::Short(130)));
        assert!(!a.buy(&l, 5, Purchase::Plate));
        assert_eq!(a.frame.players[5].credits, 520);
        assert_eq!(quote(&a, 0, Purchase::Plate), Ok(650));
        a.frame.status.phase = Phase::Live;
        assert!(!a.buy(&l, 0, Purchase::Plate));
        assert_eq!(a.frame.players[0].credits, 900);
        assert_eq!(a.frame.players[0].armor, 0);
        a.rules.mode = Mode::TeamDeathmatch;
        assert_eq!(quote(&a, 5, tool), Err(BuyError::Unavailable));
        assert!(!a.buy(&l, 0, Purchase::Weapon(Kind::Blade)));
        assert_eq!(quote(&a, 0, gun), Ok(0));
        assert!(a.buy(&l, 0, gun));
        a.frame.players[0].kit.slots[0].as_mut().unwrap().ammo = 1;
        assert!(!a.buy(&l, 0, gun));
        assert_eq!(a.frame.players[0].kit.gun().ammo, 1);
        assert_eq!(a.frame.players[0].credits, 900);
        a.frame.players[0].hp = 0;
        assert_eq!(quote(&a, 0, Purchase::Plate), Err(BuyError::Closed));
    }
    #[test]
    fn server_hitscan_rewind() {
        let l = level();
        let mut a = Arena::new(&l, Rules::default());
        a.frame.status.phase = Phase::Live;
        a.frame.players[5].body.feet = Vec3::new(0., 0., 16.);
        a.frame.players[0].kit = Kit::new(&l.catalog, true);
        let mut cmds = [Command::default(); 10];
        a.step(&l, cmds, [0; 10]);
        a.frame.players[5].body.feet.x = 2.;
        cmds[0].trigger.fire = true;
        a.step(&l, cmds, [1; 10]);
        assert_eq!(a.frame.players[5].hp, 0);
        assert_eq!(a.frame.players[0].kills, 1);
    }
    #[test]
    fn objective_uses_location() {
        let l = level();
        let r = Rules {
            plant: 0.25,
            disarm: 0.25,
            ..Default::default()
        };
        let mut a = Arena::new(&l, r);
        a.frame.status.phase = Phase::Live;
        let mut inputs = [Command::default(); 10];
        inputs[0].interact = true;
        for _ in 0..20 {
            a.step(&l, inputs, [0; 10]);
        }
        assert_eq!(a.frame.status.phase, Phase::Live);
        let point = Vec3::new(21., 0., -2.);
        a.frame.players[0].body.feet = point;
        for _ in 0..16 {
            a.step(&l, inputs, [0; 10]);
        }
        assert_eq!(a.frame.status.phase, Phase::Armed);
        a.frame.players[5].body.feet = point + Vec3::X;
        inputs[5].interact = true;
        for _ in 0..16 {
            a.step(&l, inputs, [0; 10]);
        }
        assert_eq!(a.frame.status.reason, Some(Reason::Disarmed));
    }
}
