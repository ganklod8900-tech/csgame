//! One responder per squad. A danger marker is a direction to watch, not
//! a sighting. Only normal visibility and reaction time can authorize a shot.
use super::{Arena, NavMesh};
use bw_shared::callouts::{Intent, Mark};
use glam::Vec3;

#[derive(Copy, Clone)]
pub(super) struct Order {
    mark: Mark,
    member: usize,
    pub goal: Option<Vec3>,
}
impl Order {
    pub fn watch(self) -> Option<Vec3> {
        (self.mark.intent == Intent::Danger).then_some(self.mark.point)
    }
}

#[derive(Default)]
pub(super) struct Orders([Option<Order>; 2]);
impl Orders {
    pub fn update(&mut self, arena: &Arena, nav: &NavMesh) {
        let f = &arena.frame;
        if !f.status.fighting() || f.status.device.is_some() {
            self.0.fill(None);
            return;
        }
        for (team, assignment) in self.0.iter_mut().enumerate() {
            let available = |i: usize| {
                let p = &f.players[i];
                p.bot && arena.enabled[i] && p.alive() && f.status.actor != Some(i as u8)
            };
            let members = team * 5..team * 5 + 5;
            let Some(observer) = members.clone().find(|&i| available(i)) else {
                *assignment = None;
                continue;
            };
            let marks = arena.squad_marks(observer);
            let Some(&mark) = marks.iter().min_by_key(|m| f.tick.wrapping_sub(m.tick)) else {
                *assignment = None;
                continue;
            };
            // Keep the choice stable while two bots approach one another.
            if assignment.is_some_and(|o| o.mark == mark && available(o.member)) {
                continue;
            }
            let distance = |i: usize| f.players[i].body.feet.distance_squared(mark.point);
            let member = members
                .filter(|&i| available(i))
                .min_by(|&i, &j| distance(i).total_cmp(&distance(j)))
                .unwrap();
            let goal = if mark.intent == Intent::Rally {
                let from = f.players[member].body.feet;
                // Cache even an unreachable projection until this marker changes.
                nav.project_from(from, mark.point)
                    .filter(|p| p.distance_squared(mark.point) < 16.)
            } else {
                None
            };
            *assignment = Some(Order { mark, member, goal });
        }
    }

    pub fn for_member(&self, i: usize) -> Option<Order> {
        self.0[i / 5].filter(|o| o.member == i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bw_modes::{Phase, Rules};
    use bw_shared::{Level, Venue, callouts::Request};
    use std::path::Path;

    #[test]
    fn callouts_assign_one_teammate_and_yield_to_an_armed_device() {
        let root = Path::new("../../assets");
        for venue in Venue::ALL {
            let level = Level::load_at(root, venue).unwrap();
            let nav = NavMesh::load(venue.file(root, "nav"), &level.world).unwrap();
            let mut a = Arena::new(&level, Rules::default());
            a.frame.status.phase = Phase::Live;
            a.frame.players[1].bot = false;
            a.frame.players[1].look.pitch = -1.2;
            let req = Request {
                slot: 1,
                tick: 0,
                round: 1,
                intent: Intent::Rally,
            };
            let point = a.mark(&level, 1, req).unwrap().point;
            let mut orders = Orders::default();
            orders.update(&a, &nav);
            let ids: Vec<_> = (0..10)
                .filter(|&i| orders.for_member(i).is_some())
                .collect();
            assert_eq!(ids.len(), 1);
            let id = ids[0];
            assert!(id < 5 && id != 1);
            let order = orders.for_member(id).unwrap();
            assert!(order.goal.unwrap().distance(point) < 4.);
            assert!(order.watch().is_none());
            a.frame.players[id].hp = 0;
            orders.update(&a, &nav);
            assert!(orders.for_member(id).is_none() && orders.0[0].is_some());
            a.frame.tick = 180;
            a.mark(
                &level,
                1,
                Request {
                    tick: 180,
                    intent: Intent::Danger,
                    ..req
                },
            )
            .unwrap();
            orders.update(&a, &nav);
            assert_eq!(orders.0[0].unwrap().watch(), Some(point));
            assert!(orders.0[0].unwrap().goal.is_none() && orders.0[1].is_none());
            a.frame.status.device = Some(point);
            a.frame.status.phase = Phase::Armed;
            orders.update(&a, &nav);
            assert!(orders.0.iter().all(Option::is_none));
        }
    }
}
