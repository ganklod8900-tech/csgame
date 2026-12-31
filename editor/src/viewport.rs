use super::*;
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, vec2};
use glam::Mat4;
use tide_scene::Kind;
use tide_ui::{MINT, ORANGE, PAPER, glass, mono, text};
struct Project {
    vp: Mat4,
    screen: Rect,
    p: Painter,
}
impl Project {
    fn at(&self, v: Vec3) -> Option<Pos2> {
        let c = self.vp * v.extend(1.);
        if c.w < 0.05 {
            return None;
        }
        Some(
            self.screen.center()
                + vec2(c.x * self.screen.width(), -c.y * self.screen.height()) * (0.5 / c.w),
        )
    }
    fn line(&self, a: Vec3, b: Vec3, c: Color32, thick: f32) {
        if let (Some(a), Some(b)) = (self.at(a), self.at(b)) {
            self.p.line_segment([a, b], Stroke::new(thick, c));
        }
    }
    fn wire(&self, c: Vec3, size: Vec3, tint: Color32, w: f32) {
        for a in [0_i32, 1, 2, 3, 4, 5, 6, 7] {
            let t = |i: i32| if a & (1 << i) == 0 { -0.5 } else { 0.5 };
            let v = c + Vec3::new(t(0), t(1), t(2)) * size;
            for i in 0..3 {
                if t(i) < 0. {
                    let mut delta = Vec3::ZERO;
                    delta[i as usize] = size[i as usize];
                    self.line(v, v + delta, tint, w)
                }
            }
        }
    }
    fn ring(&self, c: Vec3, r: f32, tint: Color32) {
        let dest = |n: i32| {
            let angle = n as f32 / 48. * std::f32::consts::TAU;
            c + Vec3::new(angle.cos(), 0., angle.sin()) * r
        };
        for n in 0..48 {
            self.line(dest(n), dest(n + 1), tint, 1.8)
        }
    }
    fn pin(&self, at: Pos2, id: &str, color: Color32, selected: bool) {
        let radius = if selected { 14. } else { 9. };
        self.p.circle_filled(at, radius, glass(236));
        self.p.circle_stroke(
            at,
            radius,
            Stroke::new(if selected { 2.5_f32 } else { 1.2 }, color),
        );
        if !id.is_empty() {
            text(&self.p, at, Align2::CENTER_CENTER, id, mono(12.), color)
        }
    }
}
impl Studio {
    pub(crate) fn viewport(&mut self, ui: &mut Ui, cam: Camera) {
        let rect = ui.max_rect();
        let screen = ui.ctx().content_rect();
        let draw = Project {
            vp: cam.vp(screen.aspect_ratio()),
            screen,
            p: ui.painter().with_clip_rect(rect),
        };
        let p = &draw.p;
        let response = ui.interact(rect, ui.id().with("scene"), Sense::click_and_drag());
        self.viewport_hovered = response.hovered();
        if self.inspecting() {
            if response.dragged_by(egui::PointerButton::Primary) {
                let drag = response.drag_delta();
                self.preview.orbit -= drag.x * 0.008;
                self.preview.tilt = (self.preview.tilt + drag.y * 0.006).clamp(-1.48, 1.48);
            }
            if response.hovered() {
                self.preview.zoom = (self.preview.zoom
                    * (-ui.input(|i| i.smooth_scroll_delta.y) * 0.003).exp())
                .clamp(0.26, 4.);
            }
            if self.tool == Tool::Hitbox {
                let b = self.doc.data.boxes;
                for (i, size) in [b.head, b.body, b.legs].into_iter().enumerate() {
                    draw.wire(
                        Vec3::Y * b.height[i],
                        size * 2.,
                        [ORANGE, MINT, PAPER][i],
                        1.87,
                    );
                }
            }
            let entry = &self.entries[self.preview.index];
            let panel = Rect::from_min_size(rect.left_top() + vec2(14., 12.), vec2(248., 31.));
            p.rect_filled(panel, 2., glass(199));
            text(
                p,
                panel.left_center() + vec2(9., 0.),
                Align2::LEFT_CENTER,
                &entry.file,
                mono(13.),
                PAPER,
            );
            return;
        }
        if self.navigation {
            let ink = Color32::from_rgba_unmultiplied(12, 240, 193, 154);
            for pt in self.nav.cells() {
                if let Some(xy) = draw.at(pt + Vec3::Y * 0.05)
                    && rect.contains(xy)
                {
                    let r = (42. / cam.eye.distance(pt).max(0.1)).clamp(0.82, 3.6);
                    p.rect_filled(Rect::from_center_size(xy, vec2(r, r)), 0., ink);
                }
            }
        }
        let hover = response.hover_pos();
        let mut best = None;
        let mut distance = 18.;
        let map = &self.doc.data.map;
        if self.overlay && self.follow.is_none() {
            for node in Node::all(map) {
                let selected = node == self.pick;
                let Some(center) = node.position(map) else {
                    continue;
                };
                let Some(xy) = draw.at(center) else { continue };
                let color = if selected { ORANGE } else { MINT };
                match node.0 {
                    Kind::Solid => {
                        if !self.show_boxes && !selected {
                            continue;
                        }
                        draw.wire(
                            center,
                            map.solids[node.1].size,
                            if selected {
                                ORANGE
                            } else {
                                Color32::from_rgba_unmultiplied(61, 253, 221, 133)
                            },
                            if selected { 2.3 } else { 0.8 },
                        );
                        p.circle_filled(xy, 3., color);
                    }
                    Kind::Spawn => {
                        let sp = map.spawns[node.1];
                        let dir = Look {
                            yaw: sp.yaw,
                            pitch: 0.,
                        }
                        .forward();
                        let tint = if sp.side == 0 { MINT } else { ORANGE };
                        draw.line(center, center + dir * 1.35, tint, 2.);
                        draw.pin(xy, &(node.1 % 5 + 1).to_string(), tint, selected);
                    }
                    Kind::Site => {
                        draw.ring(center + Vec3::Y * 0.12, map.sites[node.1].radius, color);
                        draw.pin(xy, if node.1 == 0 { "A" } else { "B" }, color, true);
                    }
                    Kind::Light => {
                        if selected || self.pick.0 == Kind::Light {
                            let l = map.lights[node.1];
                            let c = Color32::from_rgb(255, 226, 130);
                            draw.pin(xy, "+", c, selected);
                            if selected {
                                draw.ring(center, l.radius, c);
                            }
                        } else {
                            continue;
                        }
                    }
                    Kind::Ladder => draw.line(
                        center,
                        center + Vec3::Y * map.ladders[node.1].height,
                        color,
                        2.,
                    ),
                    kind => {
                        if self.pick.0 != kind {
                            continue;
                        }
                        draw.pin(
                            xy,
                            match kind {
                                Kind::Target => "T",
                                Kind::Cover => "C",
                                _ => "D",
                            },
                            color,
                            selected,
                        )
                    }
                }
                if let Some(mouse) = hover
                    && xy.distance(mouse) < distance
                {
                    distance = xy.distance(mouse);
                    best = Some(node);
                }
                if selected {
                    for (axis, color) in [
                        (Vec3::X, ORANGE),
                        (Vec3::Y, MINT),
                        (Vec3::Z, Color32::LIGHT_BLUE),
                    ] {
                        draw.line(center, center + axis * 1.6, color, 2.);
                    }
                }
            }
        }
        if let Some(n) = best {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                self.pick = n;
            }
            if response.double_clicked() {
                self.pick = n;
                self.action = Some(Action::Focus);
            }
        }
        let banner = match &self.play {
            Some(s) => format!(
                "{}     {:02}  :  {:02}     {:02}s    /    TICK {:06}",
                if s.paused { "PAUSE" } else { "LIVE" },
                s.sim.frame.status.score[0],
                s.sim.frame.status.score[1],
                s.sim.frame.status.remaining.ceil(),
                s.sim.frame.tick
            ),
            None => format!(
                "{}  /  {}   ·   {} NAV",
                map.name.to_uppercase(),
                map.solids.len(),
                self.nav.cells().count()
            ),
        };
        let area = Rect::from_min_size(rect.left_top() + vec2(14., 12.), vec2(306., 31.));
        p.rect_filled(area, 2., glass(204));
        text(
            p,
            area.center(),
            Align2::CENTER_CENTER,
            banner,
            FontId::monospace(12.),
            PAPER,
        );
        let selected = if self.play.is_none() {
            self.pick.position(map)
        } else {
            None
        };
        if let Some(name) = self.assets.places.at(selected.unwrap_or(cam.eye)) {
            let area = area.translate(vec2(0., 35.));
            p.rect_filled(area, 2., glass(204));
            let label = if selected.is_some() {
                "Объект"
            } else {
                "Камера"
            };
            text(
                p,
                area.center(),
                Align2::CENTER_CENTER,
                format!("{label}   ·   {name}"),
                FontId::proportional(13.),
                MINT,
            );
        }
    }
}
