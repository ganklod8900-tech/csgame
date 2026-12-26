//! Inspect the same operator rigs, reload timing and weapon poses as a live round.
use super::*;
use crate::content::{animated, mount, mount_reload, reload_sample};
use bw_weapons::Spec;

const RATES: [f32; 3] = [1., 0.5, 0.25];

#[derive(Default)]
pub(super) struct Armory {
    pub selection: Kind,
    pub rotation: f32,
    pub operator: bool,
    held: Option<Arc<Pose>>,
    clock: Transport,
}

#[derive(Default)]
struct Transport {
    paused: bool,
    empty: bool,
    rate: usize,
    fraction: f32,
}

impl Transport {
    fn seconds(&self, spec: &Spec) -> f32 {
        if self.empty {
            spec.empty_time
        } else {
            spec.reload_time
        }
    }
    fn advance(&mut self, dt: f32, spec: &Spec) {
        if !self.paused {
            let delta = RATES[self.rate] * dt / self.seconds(spec);
            self.fraction = (self.fraction + delta).rem_euclid(1.);
        }
    }
    fn seek(&mut self, fraction: f32) {
        self.paused = true;
        self.fraction = fraction.clamp(0., 1.);
    }
    fn keys(&mut self, ui: &Ui, spec: &Spec) {
        // One step is 1/60 s of the configured game action, regardless of
        // playback speed. Avoid repeat-toggling play while space is held.
        ui.input_mut(|input| {
            let plain = Modifiers::NONE;
            let once = input.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: Key::Space,
                        pressed: true,
                        repeat: false,
                        ..
                    }
                )
            });
            if input.consume_key(plain, Key::Space) && once {
                self.paused = !self.paused;
            }
            if input.consume_key(plain, Key::Home) {
                self.seek(0.);
            }
            if input.consume_key(plain, Key::End) {
                self.seek(1.);
            }
            for (key, delta) in [(Key::ArrowRight, 1.), (Key::ArrowLeft, -1.)] {
                let times = input.count_and_consume_key(plain, key);
                if times > 0 {
                    self.seek(self.fraction + delta * times as f32 / (60. * self.seconds(spec)));
                }
            }
        });
    }
    fn switch(&mut self, empty: bool) {
        if self.empty != empty {
            self.empty = empty;
            if !self.paused {
                self.fraction = 0.;
            }
        }
    }
}

fn has_reload(item: Kind) -> bool {
    matches!(
        item,
        Kind::Rifle | Kind::Pistol | Kind::Smg | Kind::Shotgun | Kind::Marksman
    )
}

impl Armory {
    pub fn select(&mut self, item: Kind) {
        self.selection = item;
        self.rotation = 0.;
        if !self.clock.paused {
            self.clock.fraction = 0.;
        }
    }

    pub fn advance(&mut self, dt: f32, level: &Level) {
        if self.operator && has_reload(self.selection) {
            self.clock.advance(dt, &level.catalog[self.selection]);
        }
    }

    pub fn outfit(
        &mut self,
        scene: &mut Scene<'_>,
        g: &Graphics,
        a: &Assets,
        faction: usize,
        spot: Vec3,
        pose: &mut Option<Arc<Pose>>,
    ) {
        let root = Mat4::from_rotation_translation(
            Quat::from_rotation_y(2.535 - scene.camera.look.yaw + self.rotation),
            spot.with_y(0.),
        );
        let body = a.operators[faction][0];
        let gun = a.weapons[self.selection.index()][1];
        let rig = g.rig(body);
        let item = g.rig(gun);
        let q = self.clock.fraction;
        let frame = animated(pose, rig, Sample::repeat("Idle", q * 2.).into(), root);
        let actor = Arc::make_mut(frame);
        let reload = has_reload(self.selection);
        let transform = if reload {
            if let Some(chest) = rig.node("Chest") {
                actor.overlay(rig, root, chest, reload_sample(false, q).into(), 1.);
            }
            mount_reload(
                actor,
                rig,
                root,
                item,
                0.,
                reload_sample(self.clock.empty, q),
                &mut self.held,
            )
        } else {
            mount(actor, rig, root, item, 0., 1.)
        };
        scene.draws.push(Draw::new(body, root).posed(frame));
        if let Some(transform) = transform {
            let draw = Draw::new(gun, transform);
            scene.draws.push(if reload && let Some(held) = &self.held {
                draw.posed(held)
            } else {
                draw
            });
        }
    }

    pub fn panel(&mut self, ui: &mut Ui, bounds: Rect, faction: &mut usize, spec: &Spec) {
        let p = ui.painter().clone();
        let origin = bounds.left_top();
        let end = bounds.right_bottom();
        let modes = Rect::from_min_size(pos2(end.x - 334., origin.y - 5.), vec2(334., 35.));
        block(&p, modes.expand(3.), glass(235));
        for (i, label) in ["Модель", "SOUNDER", "CINDER"].into_iter().enumerate() {
            let active = if i == 0 {
                !self.operator
            } else {
                self.operator && i == *faction + 1
            };
            let at = modes.min + vec2(i as f32 * 112., 0.);
            if chip(
                ui,
                Rect::from_min_size(at, vec2(110., 35.)),
                label,
                active,
                if i == 2 { ORANGE } else { MINT },
            ) {
                self.operator = i > 0;
                if self.operator {
                    *faction = i - 1;
                }
                self.rotation = 0.;
            }
        }
        let reload = self.operator && has_reload(self.selection);
        let grip = Rect::from_min_max(
            origin + vec2(0., 40.),
            end - vec2(0., if reload { 91. } else { 74. }),
        );
        let drag = ui
            .interact(grip, Id::new("armory.turn"), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Grab);
        if drag.dragged() {
            self.rotation += drag.drag_delta().x * 0.013;
        }
        if drag.double_clicked() {
            self.rotation = 0.;
        }
        let hint = "Перетаскивание  /  поворот      Двойной щелчок  /  сброс";
        if reload {
            let bar = Rect::from_min_max(
                pos2(origin.x.max(end.x - 620.), end.y - 87.),
                end + vec2(0., 9.),
            );
            block(&p, bar, glass(238));
            text(
                &p,
                bar.left_top() + vec2(14., 11.),
                Align2::LEFT_TOP,
                spec.name.to_uppercase(),
                title(26.),
                PAPER,
            );
            let row = bar.right_top() + vec2(-13., 10.);
            let timing = &mut self.clock;
            timing.keys(ui, spec);
            for (label, empty, x, w) in [
                ("Обычная", false, 364., 87.),
                ("Пустой магазин", true, 274., 126.),
            ] {
                if chip(
                    ui,
                    Rect::from_min_size(row - vec2(x, 0.), vec2(w, 30.)),
                    label,
                    timing.empty == empty,
                    MINT,
                ) {
                    timing.switch(empty);
                }
            }
            let speed = ["1×", "½×", "¼×"][timing.rate];
            if chip(
                ui,
                Rect::from_min_size(row - vec2(141., 0.), vec2(47., 30.)),
                speed,
                false,
                PAPER,
            ) {
                timing.rate = (timing.rate + 1) % RATES.len();
            }
            let play = if timing.paused {
                "Продолжить"
            } else {
                "Пауза"
            };
            if chip(
                ui,
                Rect::from_min_size(row - vec2(91., 0.), vec2(91., 30.)),
                play,
                timing.paused,
                MINT,
            ) {
                timing.paused = !timing.paused;
            }
            let track = Rect::from_min_max(
                bar.left_bottom() + vec2(16., -43.),
                bar.right_bottom() - vec2(16., 24.),
            );
            let input = ui
                .interact(track, Id::new("armory.seek"), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::PointingHand);
            if (input.dragged() || input.clicked())
                && let Some(cursor) = input.interact_pointer_pos()
            {
                timing.seek((cursor.x - track.left()) / track.width());
            }
            let cursor = track.left_center() + vec2(track.width() * timing.fraction, 0.);
            p.line_segment(
                [track.left_center(), track.right_center()],
                Stroke::new(3_f32, Color32::from_rgb(52, 79, 89)),
            );
            p.line_segment([track.left_center(), cursor], Stroke::new(3_f32, MINT));
            p.circle_filled(cursor, if input.hovered() { 6. } else { 4.5 }, PAPER);
            let duration = timing.seconds(spec);
            let elapsed = duration * timing.fraction;
            text(
                &p,
                bar.left_bottom() + vec2(14., -6.),
                Align2::LEFT_BOTTOM,
                "Мышь  /  поворот      Стрелки  /  шаг      Пробел  /  пауза",
                FontId::proportional(11.),
                DIM,
            );
            text(
                &p,
                bar.right_bottom() - vec2(14., 6.),
                Align2::RIGHT_BOTTOM,
                format!("{elapsed:.2}  /  {duration:.2} с"),
                mono(12.),
                MINT,
            );
        } else {
            text(
                &p,
                end - vec2(0., 35.),
                Align2::RIGHT_BOTTOM,
                spec.name.to_uppercase(),
                title(43.),
                MINT,
            );
            text(
                &p,
                end - vec2(0., 15.),
                Align2::RIGHT_BOTTOM,
                format!(
                    "Урон  {}    /    Магазин  {}    /    Цена  {} ¤",
                    spec.damage, spec.clip, spec.price
                ),
                FontId::proportional(15.),
                PAPER,
            );
            text(
                &p,
                end + vec2(0., 5.),
                Align2::RIGHT_BOTTOM,
                hint,
                FontId::proportional(12.),
                DIM,
            );
        }
    }
}

fn chip(ui: &mut Ui, rect: Rect, label: &str, active: bool, accent: Color32) -> bool {
    let r = ui
        .interact(rect, Id::new(("armory.button", label)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hot = r.hovered() || r.has_focus();
    ui.painter().rect_filled(
        rect,
        2.,
        if hot {
            PAPER
        } else if active {
            accent
        } else {
            Color32::from_rgb(32, 54, 65)
        },
    );
    text(
        ui.painter(),
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.),
        if hot || active { INK } else { PAPER },
    );
    r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bw_weapons::Catalog;
    use std::path::Path;

    #[test]
    fn replay_respects_weapon_time_speed_and_seek() {
        let c = Catalog::load(Path::new("../../assets")).unwrap();
        for item in Kind::ALL {
            assert_eq!(has_reload(item), item.index() < 5);
            if !has_reload(item) {
                continue;
            }
            let spec = &c[item];
            for (rate, factor) in RATES.into_iter().enumerate() {
                let mut t = Transport {
                    rate,
                    ..Default::default()
                };
                t.advance(0.75 * spec.reload_time / factor, spec);
                assert!((t.fraction - 0.75).abs() < 0.00001);
                t.advance(0.5 * spec.reload_time / factor, spec);
                assert!((t.fraction - 0.25).abs() < 0.00001);
                t.seek(0.47);
                t.switch(true);
                t.advance(0.8, spec);
                assert!(t.paused && t.empty && t.fraction == 0.47);
                t.seek(2.);
                assert_eq!(t.fraction, 1.);
                t.paused = false;
                t.advance(0.1 * spec.empty_time / factor, spec);
                assert!((t.fraction - 0.1).abs() < 0.00001);
                t.switch(false);
                assert_eq!(t.fraction, 0.);
            }
        }
    }

    #[test]
    fn switching_weapons_compares_a_paused_pose_and_resets_an_active_loop() {
        let mut view = Armory {
            operator: true,
            rotation: 2.,
            ..Default::default()
        };
        view.clock.seek(0.6);
        view.select(Kind::Shotgun);
        assert!(view.operator && view.clock.paused);
        assert_eq!(view.rotation, 0.);
        assert_eq!(view.clock.fraction, 0.6);
        view.clock.paused = false;
        view.select(Kind::Pistol);
        assert_eq!(view.clock.fraction, 0.);
    }
}
