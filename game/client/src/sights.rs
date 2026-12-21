//! Optional aim guide in logical viewport points. This module cannot send data
//! to simulation, sample the shot RNG or reveal the position of a target.
use bw_shared::{Level, Player};
use bw_weapons::Kind;
use egui::{Align2, Color32, Painter, Pos2, Rect, Sense, Slider, Stroke, Ui, Vec2, vec2};
use serde::{Deserialize, Serialize};
use tide_ui::{DIM, INK, MINT, PAPER, glass, mono};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
enum Form {
    #[default]
    Cross,
    Tee,
    Ring,
    Dot,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reticle {
    form: Form,
    color: [u8; 3],
    length: f32,
    gap: f32,
    width: f32,
    dot: bool,
    outline: bool,
    live: bool,
    zoom_ratio: f32,
}
impl Default for Reticle {
    fn default() -> Self {
        Self {
            form: Form::Cross,
            color: [103, 247, 211],
            length: 6.,
            gap: 4.2,
            width: 1.66,
            dot: true,
            outline: true,
            live: false,
            zoom_ratio: 0.58,
        }
    }
}

// Fire::direction normalizes a vector through the unit-depth disc. The
// perspective divide cancels that normalization. FOV is vertical, in radians.
fn project(radius: f32, height: f32, fov_y: f32) -> f32 {
    radius * height * 0.5 / (0.5 * fov_y).tan()
}

impl Reticle {
    pub fn sensitivity(&self, zoom: f32) -> f32 {
        1. + (self.zoom_ratio.clamp(0.1, 1.5) - 1.) * zoom.clamp(0., 1.)
    }
    pub fn spread(&self, player: &Player, level: &Level, height: f32, fov_y: f32) -> f32 {
        let kit = &player.kit;
        let kind = kit.kind();
        if !self.live || kind.grenade() || kind == Kind::Blade || self.form == Form::Dot {
            return 0.;
        }
        let body = &player.body;
        let radius = kit.dispersion(
            &level.catalog,
            body.velocity.with_y(0.).length(),
            !body.grounded,
            body.crouched,
        );
        project(radius, height, fov_y)
    }
    fn gap_px(&self, scale: f32, projected: f32) -> f32 {
        let minimum = self.gap.clamp(1., 18.) * scale;
        if self.live {
            minimum.max(projected)
        } else {
            minimum
        }
    }
    pub fn paint(&self, p: &Painter, center: Pos2, scale: f32, projected: f32) {
        let [r, g, b] = self.color;
        let color = Color32::from_rgb(r, g, b);
        let width = self.width.clamp(0.6, 4.) * scale;
        let length = self.length.clamp(2., 20.) * scale;
        let gap = self.gap_px(scale, projected);
        let stroke = Stroke::new(width, color);
        let edge = Stroke::new(width + 1.69 * scale, glass(204));
        match self.form {
            Form::Cross | Form::Tee => {
                for axis in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
                    if self.form == Form::Tee && axis.y < 0. {
                        continue;
                    }
                    let line = [center + axis * gap, center + axis * (gap + length)];
                    if self.outline {
                        p.line_segment(line, edge);
                    }
                    p.line_segment(line, stroke);
                }
            }
            Form::Ring => {
                if self.outline {
                    p.circle_stroke(center, gap, edge);
                }
                p.circle_stroke(center, gap, stroke);
            }
            Form::Dot => {}
        }
        if self.dot || self.form == Form::Dot {
            let only = self.form == Form::Dot;
            let radius = width * if only { 1.3 } else { 0.77 };
            if only && self.outline {
                p.circle_filled(center, radius + scale, glass(215));
            }
            p.circle_filled(center, radius, if only { color } else { PAPER });
        }
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.), Sense::hover());
        let mut left = rect;
        left.set_right(rect.center().x);
        let right = Rect::from_min_max(left.right_top(), rect.right_bottom());
        for (area, bg, fg, label) in [
            (left, INK, DIM, "ТЕНЬ"),
            (right, Color32::from_rgb(212, 226, 222), INK, "СВЕТ"),
        ] {
            let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
            p.rect_filled(area, 2., bg);
            p.text(
                area.left_top() + vec2(8., 6.),
                Align2::LEFT_TOP,
                label,
                mono(10.),
                fg,
            );
            self.paint(&p, area.center(), 1.1, 0.);
        }
        ui.horizontal_wrapped(|ui| {
            for (v, title) in [
                (Form::Cross, "Крест"),
                (Form::Tee, "Т-образный"),
                (Form::Ring, "Кольцо"),
                (Form::Dot, "Точка"),
            ] {
                ui.selectable_value(&mut self.form, v, title);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Цвет");
            ui.color_edit_button_srgb(&mut self.color);
            ui.checkbox(&mut self.outline, "Обводка");
            if self.form != Form::Dot {
                ui.checkbox(&mut self.dot, "Центр");
            }
        });
        ui.add(Slider::new(&mut self.width, 0.6..=4.).text("Толщина"));
        if matches!(self.form, Form::Cross | Form::Tee) {
            ui.add(Slider::new(&mut self.length, 2.0..=20.).text("Длина"));
        }
        if self.form != Form::Dot {
            ui.add(Slider::new(&mut self.gap, 1.0..=18.).text("Зазор"));
            ui.checkbox(&mut self.live, "Расширять прицел при разбросе");
            if self.live {
                ui.weak("Зазор увеличится, когда радиус разброса превысит заданный минимум.");
            }
        }
        ui.separator();
        ui.add(
            Slider::new(&mut self.zoom_ratio, 0.1..=1.5)
                .step_by(0.01)
                .suffix("×")
                .text("Чувствительность в прицеле"),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Сбросить прицел").clicked() {
                *self = Self::default();
            }
            ui.colored_label(MINT, "Оптика сохраняет свою сетку.");
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_sensitivity_is_bounded_and_interpolated() {
        let s = Reticle::default();
        assert_eq!(s.sensitivity(-1.), 1.);
        assert!((s.sensitivity(0.5) - 0.79).abs() < 1e-6);
        assert!((s.sensitivity(1.) - 0.58).abs() < 1e-6);
        let high = Reticle {
            zoom_ratio: 18.,
            ..s
        };
        assert_eq!(high.sensitivity(3.), 1.5);
    }
    #[test]
    fn dynamic_radius_uses_focal_length_and_minimum_gap() {
        let value = Reticle::default();
        assert_eq!(value.gap_px(2., 31.), 8.4);
        let live = Reticle {
            live: true,
            ..value
        };
        let fov = 90_f32.to_radians();
        assert!((project(0.04, 1080., fov) - 21.6).abs() < 1e-4);
        assert!(project(0.04, 1080., fov * 0.5) > 43.);
        assert_eq!(live.gap_px(1., 0.), 4.2);
        assert_eq!(live.gap_px(2., 31.), 31.);
    }
    #[test]
    fn settings_round_trip_and_older_profiles_load_defaults() {
        let defaults: crate::Prefs = serde_json::from_str(r#"{"sensitivity":2.2}"#).unwrap();
        assert_eq!(defaults.reticle, Reticle::default());
        let edited = Reticle {
            form: Form::Ring,
            color: [255, 192, 44],
            live: true,
            zoom_ratio: 0.42,
            ..defaults.reticle
        };
        let file = serde_json::to_vec(&crate::Prefs {
            reticle: edited,
            ..defaults
        })
        .unwrap();
        let saved: crate::Prefs = serde_json::from_slice(&file).unwrap();
        assert_eq!(saved.reticle, edited);
        assert_eq!(saved.sensitivity, 2.2);
    }
}
