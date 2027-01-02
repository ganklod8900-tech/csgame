//! Camera-space squad markers. A label always sits above or beside the sight,
//! even when the marked point is exactly under the crosshair.
use crate::{
    controls::{Action, Controls},
    match_ui::Log,
    performance::scale,
};
use bw_modes::Mode;
use bw_session::{Live, View};
use bw_shared::{
    Level,
    callouts::{COOLDOWN_SECS, Intent, LIFETIME_SECS, Request},
    wire,
};
use egui::{
    Align2, Color32, Context, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Shape, Stroke, vec2,
};
use glam::Vec3;
use tide_assets::places::Places;
use tide_core::Camera;
use tide_input::Input;
use tide_ui::{INK, MINT, ORANGE, PAPER, block, glass, text, title};

pub fn newest(old: Option<&View>, next: &View) -> Option<bw_shared::callouts::Mark> {
    next.marks
        .iter()
        .copied()
        .filter(|m| old.is_none_or(|v| v.marks.0[m.source as usize % 5] != Some(*m)))
        .min_by_key(|m| next.frame.tick.wrapping_sub(m.tick))
}
pub fn input(
    input: &mut Input,
    controls: &Controls,
    v: &View,
    l: &Level,
    live: &Live,
    log: &mut Log,
) {
    let rally = controls.take(input, Action::Rally);
    let danger = controls.take(input, Action::Danger);
    if !danger && !rally {
        return;
    }
    let f = &v.frame;
    if !matches!(v.rules.mode, Mode::Relay | Mode::TeamDeathmatch) {
        return log.alert("Метки доступны в командных режимах");
    }
    if !f.players[v.id].alive() || !f.status.fighting() || v.waiting_for != 0 {
        return log.alert("Поставить метку можно только в бою");
    }
    if let Some(previous) = v.marks.0[v.id % 5] {
        let left = COOLDOWN_SECS as f32 - previous.age(f.tick, v.rules.hz);
        if left > 0. {
            return log.alert(format!("Следующая метка через {left:.1} с"));
        }
    }
    if f.callout_point(l, v.id).is_none() {
        return log.alert("Укажите видимую поверхность");
    }
    live.action(wire::Action::Mark(Request {
        slot: v.id as u8,
        tick: f.tick,
        round: f.status.round,
        intent: if danger {
            Intent::Danger
        } else {
            Intent::Rally
        },
    }));
}

#[derive(Debug)]
struct Anchor {
    at: Pos2,
    arrow: Option<egui::Vec2>,
}

// Compute an inset edge indicator also for points behind the camera. Avoid
// mirrored projections and division by tiny or negative clip-space w.
fn project(cam: Camera, point: Vec3, screen: Rect, unit: f32) -> Anchor {
    let rel = cam.look.rotation().conjugate() * (point - cam.eye);
    let centre = screen.center();
    let mut dir = vec2(rel.x, -rel.y);
    let half = (screen.size() * 0.5 - vec2(105., 130.) * unit).max(vec2(1., 1.));
    if rel.z < -0.045 {
        let offset = dir * (screen.height() * 0.5 / ((cam.fov_y * 0.5).tan() * -rel.z));
        if offset.x.abs() <= half.x && offset.y.abs() <= half.y {
            return Anchor {
                at: centre + offset,
                arrow: None,
            };
        }
    } else if rel.z > 0. {
        // Turning left/right is more useful than pointing up at a rear contact.
        dir.y = dir.y.max(rel.z * 0.65);
    }
    if dir.length_sq() < 1e-8 {
        dir = vec2(0., 1.);
    }
    let ratio = (dir.x.abs() / half.x).max(dir.y.abs() / half.y);
    Anchor {
        at: centre + dir / ratio,
        arrow: Some(dir.normalized()),
    }
}

fn icon(p: &Painter, at: Pos2, radius: f32, kind: Intent, tint: Color32) {
    let shape = if kind == Intent::Rally {
        vec![
            at - vec2(0., radius),
            at + vec2(radius, 0.),
            at + vec2(0., radius),
            at - vec2(radius, 0.),
        ]
    } else {
        vec![
            at - vec2(0., radius),
            at + vec2(radius, 0.83 * radius),
            at + vec2(-radius, 0.83 * radius),
        ]
    };
    p.add(Shape::convex_polygon(
        shape,
        tint,
        Stroke::new(1.4_f32, INK),
    ));
    if kind == Intent::Rally {
        p.circle_filled(at, radius * 0.31, INK);
    } else if radius >= 6. {
        p.line_segment(
            [at - vec2(0., radius * 0.36), at + vec2(0., radius * 0.19)],
            Stroke::new(radius * 0.2, INK),
        );
        p.circle_filled(at + vec2(0., radius * 0.46), radius * 0.115, INK);
    }
}

pub fn draw(ctx: &Context, camera: Camera, v: &View, places: &Places) {
    if v.marks.0.iter().all(Option::is_none) {
        return;
    }
    let screen = ctx.content_rect();
    let unit = scale(screen);
    let radar = crate::ui::radar_rect(unit);
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let mut marks = v.marks.0;
    marks.sort_unstable_by_key(|m| m.map_or(u32::MAX, |m| v.frame.tick.wrapping_sub(m.tick)));
    let mut labels = [Rect::NOTHING; 5];
    for (i, m) in marks.into_iter().flatten().enumerate() {
        let age = m.age(v.frame.tick, v.rules.hz);
        let remain = LIFETIME_SECS as f32 - age;
        if remain <= 0. {
            continue;
        }
        let (label, tint) = match m.intent {
            Intent::Rally => ("СБОР", MINT),
            Intent::Danger => ("ОПАСНО", ORANGE),
        };
        let ring = crate::ui::radar_point(radar, m.point);
        let ring = radar.shrink(7. * unit).clamp(ring);
        if age < 0.8 {
            p.circle_stroke(
                ring,
                (7. + 10. * age) * unit,
                Stroke::new(1.8 * unit, tint.gamma_multiply(1. - age / 0.8)),
            );
        }
        icon(&p, ring, 7.2 * unit, m.intent, tint);

        let Anchor { at, arrow } = project(camera, m.point, screen, unit);
        let pin = at - vec2(0., 44.) * unit;
        // Leave the aiming reticle clear. When several players mark the
        // same position, retain every radar pin but just the newest label.
        let mut rect = Rect::from_center_size(pin, vec2(170., 42.) * unit);
        if rect.intersects(Rect::from_center_size(
            screen.center(),
            vec2(40., 40.) * unit,
        )) {
            rect = rect.translate(vec2(0., screen.center().y - 26. * unit - rect.bottom()));
        }
        let mut hud = radar;
        hud.max.y += 65. * unit;
        if rect.intersects(hud.expand(6. * unit)) {
            rect = rect.translate(vec2(0., hud.bottom() + 10. * unit - rect.top()));
        }
        if labels[..i]
            .iter()
            .any(|r| r.intersects(rect.expand(2. * unit)))
        {
            continue;
        }
        labels[i] = rect;
        let d = camera.eye.distance(m.point);
        let name = if m.source as usize == v.id {
            "ВЫ".to_owned()
        } else {
            v.frame.players[m.source as usize]
                .name
                .chars()
                .take(9)
                .collect::<String>()
        };
        let center = rect.center();
        let bottom = rect.center_bottom();
        if let Some(dir) = arrow {
            let tip = center + vec2(dir.x * 98., dir.y * 34.) * unit;
            let base = tip - dir * 11. * unit;
            let cross = dir.rot90() * 6. * unit;
            p.add(Shape::convex_polygon(
                vec![base + cross, tip, base - cross],
                tint,
                Stroke::new(1_f32, INK),
            ));
        } else if (at - bottom).length() > 7. * unit {
            let delta = (at - bottom).normalized();
            let end = at
                - delta
                    * if at.distance(screen.center()) < 24. * unit {
                        16. * unit
                    } else {
                        3. * unit
                    };
            p.line_segment([bottom, end], Stroke::new(1.4 * unit, tint));
            if at.distance(screen.center()) > 24. * unit {
                p.circle_filled(at, 3. * unit, tint);
            }
        }
        block(&p, rect, glass(225));
        icon(
            &p,
            center - vec2(69., 0.) * unit,
            10. * unit,
            m.intent,
            tint,
        );
        text(
            &p,
            center - vec2(52., 8.) * unit,
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.5 * unit),
            tint,
        );
        text(
            &p,
            center + vec2(77., -8.) * unit,
            Align2::RIGHT_CENTER,
            format!("{d:.0} м"),
            title(14. * unit),
            PAPER,
        );
        let place = places.at(m.point);
        if place.is_some() {
            let source = Rect::from_min_max(
                center + vec2(5., -17.) * unit,
                center + vec2(44., 0.) * unit,
            );
            crate::ui::place_name(&p, source, &name, 10.5 * unit, PAPER.gamma_multiply(0.8));
        }
        let row = Rect::from_min_max(
            center + vec2(-52., 0.) * unit,
            center + vec2(77., 18.) * unit,
        );
        crate::ui::place_name(&p, row, place.unwrap_or(&name), 12.5 * unit, PAPER);
        p.line_segment(
            [
                rect.left_bottom(),
                rect.left_bottom() + vec2(rect.width() * remain / LIFETIME_SECS as f32, 0.),
            ],
            Stroke::new(2. * unit, tint),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callout_projection_is_stable_in_front_behind_and_on_the_near_plane() {
        let cam = Camera {
            eye: Vec3::ZERO,
            look: Default::default(),
            fov_y: std::f32::consts::FRAC_PI_2,
        };
        for size in [vec2(800., 600.), vec2(1280., 720.), vec2(2560., 1080.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let at = |p| project(cam, p, screen, scale(screen));
            assert_eq!(at(Vec3::NEG_Z).at, screen.center());
            assert!(at(Vec3::NEG_Z).arrow.is_none());
            for x in [
                Vec3::Z,
                Vec3::X,
                Vec3::Y,
                Vec3::ZERO,
                Vec3::new(-7., 3., 0.001),
            ] {
                let a = at(x);
                assert!(screen.contains(a.at) && a.arrow.unwrap().is_finite());
            }
            assert!(at(Vec3::Z).at.y > screen.center().y);
            assert!(at(-Vec3::X).at.x < screen.center().x);
            assert!(at(Vec3::X).at.x > screen.center().x);
        }
    }
}
