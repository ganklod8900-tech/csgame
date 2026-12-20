//! Project the recorded state through the actual overhead camera. This layer
//! belongs exclusively to the replay viewer, which owns a complete recording.
use crate::match_ui::{color, side};
use bw_modes::{Mode, Phase};
use bw_session::View;
use bw_shared::{Level, arena::Frame};
use egui::*;
use glam::Vec3;
use std::collections::VecDeque;
use tide_core::Camera;
use tide_ui::*;

const SECONDS: f32 = 3.;
pub const COUNT: usize = 48;

#[derive(Default)]
pub struct Trails {
    tracks: [VecDeque<(f32, Vec3)>; 10],
    last_round: u16,
    next: f32,
}
impl Trails {
    pub fn sample(&mut self, frame: &Frame, time: f32, jumped: bool) {
        let reset = jumped || frame.status.round != self.last_round;
        if !reset && time < self.next {
            return;
        }
        self.next = time + 1. / 16.;
        self.last_round = frame.status.round;
        for (player, line) in frame.players.iter().zip(&mut self.tracks) {
            let pos = player.body.feet;
            if reset
                || player.name.is_empty()
                || !player.alive()
                || line
                    .back()
                    .is_some_and(|(_, p)| p.distance_squared(pos) > 36.)
            {
                line.clear();
            }
            if !player.alive() || player.name.is_empty() {
                continue;
            }
            while line.front().is_some_and(|(t, _)| time - t > SECONDS) || line.len() >= COUNT {
                line.pop_front();
            }
            line.push_back((time, pos));
        }
    }
}

/// Keep numbered markers readable when several players share a doorway.
/// The leader line always ends at the true world position.
fn spread(at: Pos2, occupied: &[Pos2], separation: f32) -> Pos2 {
    let clear = |candidate: Pos2| {
        occupied
            .iter()
            .all(|o| candidate.distance(*o) >= separation)
    };
    if clear(at) {
        return at;
    }
    for n in 1..=4 {
        for i in 0..12 {
            let p = at
                + Vec2::angled(i as f32 * std::f32::consts::TAU / 12.)
                    * (n as f32 * separation * 1.03);
            if clear(p) {
                return p;
            }
        }
    }
    at
}

pub fn draw(ctx: &Context, view: &View, level: &Level, camera: Camera, trails: &Trails) {
    let screen = ctx.content_rect();
    let paint = ctx.layer_painter(LayerId::new(Order::Background, Id::new("battle-map")));
    let aspect = screen.aspect_ratio();
    let vp = camera.vp(aspect);
    let pt = |world: Vec3| {
        let clip = vp.project_point3(world);
        screen.center() + vec2(clip.x, -clip.y) * screen.size() * 0.5
    };
    let u = (screen.height() / 780.)
        .min(screen.width() / 1050.)
        .clamp(0.56, 1.8);
    let frame = &view.frame;
    let state = frame.status;
    let relay = view.rules.mode == Mode::Relay;
    let centre = screen.center();
    let radius = |v: Vec3, r: f32| pt(v).distance(pt(v + Vec3::X * r));
    block(&paint, screen, glass(76));
    if relay {
        for (i, site) in level.world.map.sites.iter().enumerate() {
            let at = pt(site.center);
            let r = radius(site.center, site.radius);
            let armed = state.phase == Phase::Armed && i == state.site as usize;
            let col = if armed { ORANGE } else { PAPER };
            paint.circle(at, r, glass(97), Stroke::new(1.6 * u, col));
            let label = at + vec2(if i == 0 { -1. } else { 1. }, 0.) * (r + 14. * u);
            paint.circle_filled(label, 12. * u, INK);
            text(
                &paint,
                label,
                Align2::CENTER_CENTER,
                if i == 0 { "A" } else { "B" },
                title(19. * u),
                col,
            );
        }
    }
    for smoke in &frame.objects.smoke {
        paint.circle(
            pt(smoke.pos),
            radius(smoke.pos, smoke.radius()),
            Color32::from_white_alpha(67),
            Stroke::new(u, PAPER),
        );
    }
    for object in &frame.objects.flying {
        paint.circle(pt(object.pos), 4. * u, ORANGE, Stroke::new(1.5 * u, INK));
    }
    for (i, line) in trails.tracks.iter().enumerate() {
        let col = color(frame.players[i].side);
        for (j, ((_, a), (_, b))) in line.iter().zip(line.iter().skip(1)).enumerate() {
            if a.distance_squared(*b) < 0.0001 {
                continue;
            }
            let alpha = (j + 1) as f32 / line.len() as f32;
            paint.line_segment(
                [pt(*a), pt(*b)],
                Stroke::new(2.3 * u, col.gamma_multiply(0.16 + 0.78 * alpha)),
            );
        }
    }
    if let Some(pos) = state.device {
        let at = pt(pos);
        paint.circle_stroke(at, 12. * u, Stroke::new(2. * u, ORANGE));
        block(
            &paint,
            Rect::from_center_size(at, vec2(10., 10.) * u),
            PAPER,
        );
    }
    let mut markers = [Pos2::ZERO; 10];
    let mut used = 0;
    for (slot, p) in frame.players.iter().enumerate() {
        if p.name.is_empty() {
            continue;
        }
        let at = pt(p.body.feet);
        let col = color(p.side);
        if !p.alive() {
            for s in [-1., 1.] {
                let d = vec2(4., 4. * s) * u;
                paint.line_segment([at - d, at + d], Stroke::new(2. * u, col));
            }
            continue;
        }
        let theta = vec2(p.look.yaw.sin(), -p.look.yaw.cos());
        let r = 10.2 * u;
        let center = spread(at, &markers[..used], r * 2.4);
        markers[used] = center;
        used += 1;
        if center != at {
            paint.line_segment([at, center], Stroke::new(1.6 * u, col));
            paint.circle_filled(at, 2.9 * u, col);
        }
        let right = theta.rot90();
        paint.add(Shape::convex_polygon(
            vec![
                center + theta * r * 2.12,
                center + theta * r * 0.64 + right * r * 0.64,
                center + theta * r * 0.64 - right * r * 0.64,
            ],
            col,
            Stroke::new(u, INK),
        ));
        paint.circle(center, r, col, Stroke::new(1.5 * u, INK));
        if state.actor == Some(p.id) {
            paint.circle_stroke(center, r + 3. * u, Stroke::new(2. * u, PAPER));
        }
        text(
            &paint,
            center,
            Align2::CENTER_CENTER,
            (slot + 1) % 10,
            mono(14. * u),
            INK,
        );
    }
    let bar = Rect::from_center_size(pos2(centre.x, screen.top() + 39. * u), vec2(396., 55.) * u);
    block(&paint, bar, glass(237));
    let seconds = state.remaining.ceil() as u32;
    text(
        &paint,
        bar.center_top() + vec2(0., 17. * u),
        Align2::CENTER_CENTER,
        format!("{:02}:{:02}", seconds / 60, seconds % 60),
        title(27. * u),
        PAPER,
    );
    let status = match state.phase {
        Phase::Buy => "ПОДГОТОВКА",
        Phase::Live => "В ИГРЕ",
        Phase::Armed => "УСТАНОВЛЕНО",
        Phase::End => "ИТОГ",
        Phase::Final => "ФИНАЛ",
    };
    text(
        &paint,
        bar.center_bottom() - vec2(0., 13. * u),
        Align2::CENTER_CENTER,
        format!("{:02}  /  {status}", state.round),
        mono(11. * u),
        if state.phase == Phase::Armed {
            ORANGE
        } else {
            DIM
        },
    );
    for team in 0u8..2 {
        let sign = if team == 0 { -1. } else { 1. };
        let col = color(team);
        let squad = match (relay, view.rules.mode == Mode::Deathmatch) {
            (true, _) if state.attack == team => "АТАКА",
            (true, _) => "ЗАЩИТА",
            (_, true) => "ЛИЧНЫЙ ЗАЧЁТ",
            _ => "КОМАНДА",
        };
        let alive = frame
            .players
            .iter()
            .filter(|p| p.side == team && !p.name.is_empty() && p.alive())
            .count();
        let score = if view.rules.mode == Mode::Deathmatch {
            frame
                .players
                .iter()
                .filter(|p| p.side == team)
                .map(|p| p.kills)
                .max()
                .unwrap_or(0)
        } else {
            state.score[team as usize]
        };
        text(
            &paint,
            bar.center() + vec2(sign * 88. * u, 0.),
            Align2::CENTER_CENTER,
            score,
            title(34. * u),
            col,
        );
        text(
            &paint,
            bar.center() + vec2(sign * 145. * u, 0.),
            Align2::CENTER_CENTER,
            side(team),
            title(21. * u),
            col,
        );
        let width =
            (screen.width() * 0.5 - screen.height() * 0.34 - 32. * u).clamp(102. * u, 210. * u);
        let x = if team == 0 {
            screen.left() + 20. * u
        } else {
            screen.right() - 20. * u - width
        };
        let start = pos2(x, centre.y - 162. * u);
        let header = Rect::from_min_size(start, vec2(width, 34. * u));
        block(&paint, header, glass(230));
        block(&paint, Rect::from_min_size(start, vec2(3., 34.) * u), col);
        text(
            &paint,
            header.left_center() + vec2(10. * u, 0.),
            Align2::LEFT_CENTER,
            squad,
            title(16. * u),
            col,
        );
        text(
            &paint,
            header.right_center() - vec2(10. * u, 0.),
            Align2::RIGHT_CENTER,
            alive,
            mono(15. * u),
            PAPER,
        );
        for (row, (slot, p)) in frame
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| p.side == team && !p.name.is_empty())
            .enumerate()
        {
            let pos = start + vec2(0., 38. + row as f32 * 58.) * u;
            let rect = Rect::from_min_size(pos, vec2(width, 54. * u));
            block(&paint, rect, glass(if p.alive() { 218 } else { 162 }));
            let tint = if p.alive() { col } else { DIM };
            let id = pos + vec2(17., 19.) * u;
            paint.circle_filled(id, 9.8 * u, tint);
            text(
                &paint,
                id,
                Align2::CENTER_CENTER,
                (slot + 1) % 10,
                mono(13. * u),
                INK,
            );
            let clip = rect.shrink2(vec2(4. * u, 0.));
            let title_clip = Rect::from_min_max(clip.min, clip.max - vec2(38. * u, 0.));
            text(
                &paint.with_clip_rect(title_clip),
                pos + vec2(34., 19.) * u,
                Align2::LEFT_CENTER,
                &p.name,
                FontId::proportional(14. * u),
                if p.alive() { PAPER } else { DIM },
            );
            text(
                &paint,
                pos + vec2(width - 8. * u, 19. * u),
                Align2::RIGHT_CENTER,
                p.hp,
                mono(13. * u),
                tint,
            );
            let line = if !p.alive() {
                "ВЫБЫЛ".into()
            } else {
                let spec = &level.catalog[p.kit.kind()];
                if width > 150. * u && relay {
                    format!("{}   /   {} ¤", spec.name, p.credits)
                } else {
                    spec.name.clone()
                }
            };
            text(
                &paint.with_clip_rect(clip),
                pos + vec2(10., 38.) * u,
                Align2::LEFT_CENTER,
                line,
                mono(11. * u),
                DIM,
            );
            if p.alive() {
                block(
                    &paint,
                    Rect::from_min_size(
                        pos + vec2(0., 51. * u),
                        vec2(width * p.hp as f32 * 0.01, 3. * u),
                    ),
                    tint,
                );
            }
        }
    }
}

#[test]
fn trails_do_not_bridge_seeks_deaths_and_rounds() -> anyhow::Result<()> {
    let level = Level::load(std::path::Path::new("../../assets"))?;
    let mut frame = bw_shared::arena::Arena::new(&level, Default::default()).frame;
    let mut trails = Trails::default();
    for i in 0..500 {
        trails.sample(&frame, i as f32 / 32., false);
    }
    assert_eq!(trails.tracks[0].len(), COUNT);
    trails.sample(&frame, 2., true);
    assert_eq!(trails.tracks[0].len(), 1);
    frame.players[1].hp = 0;
    trails.sample(&frame, 2.5, false);
    assert_eq!(trails.tracks[0].len(), 2);
    assert!(trails.tracks[1].is_empty());
    frame.status.round += 1;
    trails.sample(&frame, 2.55, false);
    assert_eq!(trails.tracks[0].len(), 1);
    Ok(())
}

#[test]
fn tightly_grouped_spawn_markers_keep_their_numbers_legible() {
    let mut placed = Vec::new();
    for _ in 0..10 {
        let pos = spread(pos2(400., 310.), &placed, 23.);
        assert!(placed.iter().all(|mark| pos.distance(*mark) >= 23.));
        placed.push(pos);
    }
}
