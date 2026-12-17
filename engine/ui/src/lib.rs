//! Tide visual theme, text styles and command console.
use anyhow::Result;
use egui::*;
use std::path::Path;
pub const MINT: Color32 = Color32::from_rgb(103, 247, 211);
pub const ORANGE: Color32 = Color32::from_rgb(255, 119, 70);
pub const PAPER: Color32 = Color32::from_rgb(244, 247, 235);
pub const INK: Color32 = Color32::from_rgb(10, 23, 30);
pub const DIM: Color32 = Color32::from_rgb(162, 185, 191);
pub fn glass(a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(8, 21, 30, a)
}
pub fn configure(ctx: &Context, root: &Path) -> Result<()> {
    let mut fonts = FontDefinitions::default();
    for (id, path) in [
        ("body", "OpenSans-Semibold.ttf"),
        ("display", "BarlowCondensed-Bold.ttf"),
    ] {
        fonts.font_data.insert(
            id.into(),
            FontData::from_owned(std::fs::read(root.join("fonts").join(path))?).into(),
        );
    }
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "body".into());
    let mut family = fonts.families[&FontFamily::Proportional].clone();
    family.insert(0, "display".into());
    fonts
        .families
        .insert(FontFamily::Name("title".into()), family);
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = Visuals::dark();
    style.visuals.panel_fill = INK;
    style.visuals.window_fill = Color32::from_rgb(14, 31, 40);
    style.visuals.window_corner_radius = CornerRadius::same(4);
    style.visuals.window_stroke = Stroke::new(1_f32, glass(240));
    style.visuals.selection.bg_fill = Color32::from_rgb(21, 109, 106);
    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(31, 54, 65);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(25, 115, 105);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(34, 91, 98);
    style.visuals.override_text_color = Some(PAPER);
    style.spacing.button_padding = vec2(12., 7.);
    style.spacing.item_spacing = vec2(10., 8.);
    ctx.set_style(style);
    Ok(())
}
pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}
pub fn text(p: &Painter, at: Pos2, anchor: Align2, t: impl ToString, font: FontId, c: Color32) {
    p.text(at, anchor, t.to_string(), font, c);
}
pub fn block(p: &Painter, r: Rect, color: Color32) {
    p.rect_filled(r, 3., color);
}
pub fn logo(p: &Painter, at: Pos2, size: f32, c: Color32) {
    let unit = size / 10.;
    for (x, k) in [(0., 1.), (3.35, 1.), (6.7, 0.54)] {
        let points = [
            (x, 8.),
            (x + 2.3, 8.),
            (x + 2.3 + 3.5 * k, 8. - 7. * k),
            (x + 3.5 * k, 8. - 7. * k),
        ];
        p.add(Shape::convex_polygon(
            points.map(|(u, v)| at + vec2(u, v) * unit).to_vec(),
            c,
            Stroke::NONE,
        ));
    }
}

/// Stores bounded scrollback and command history. A host dispatches its own
/// whitelisted game commands. Nothing typed here goes to a system shell.
#[derive(Default)]
pub struct Console {
    lines: std::collections::VecDeque<String>,
    history: std::collections::VecDeque<String>,
    cursor: usize,
    input: String,
}
impl Console {
    pub fn log(&mut self, s: impl ToString) {
        for line in s.to_string().lines() {
            if self.lines.len() >= 160 {
                self.lines.pop_front();
            }
            self.lines.push_back(line.chars().take(480).collect());
        }
    }
    pub fn show(&mut self, ui: &mut Ui, focus: bool) -> Option<String> {
        let max = (ui.available_height() - 40.).max(21.);
        ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .max_height(max)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                for line in &self.lines {
                    ui.label(
                        RichText::new(line)
                            .monospace()
                            .color(if line.starts_with('>') { MINT } else { DIM }),
                    );
                }
            });
        let response = ui.add(
            TextEdit::singleline(&mut self.input)
                .font(TextStyle::Monospace)
                .char_limit(224)
                .desired_width(f32::INFINITY)
                .hint_text("> help"),
        );
        if focus {
            response.request_focus()
        }
        if response.has_focus() {
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                self.cursor = self.cursor.saturating_sub(1);
                self.input = self.history.get(self.cursor).cloned().unwrap_or_default();
            }
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                self.cursor = (self.cursor + 1).min(self.history.len());
                self.input = self.history.get(self.cursor).cloned().unwrap_or_default();
            }
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            response.request_focus();
            let line = std::mem::take(&mut self.input);
            let s = line.trim().to_owned();
            if !s.is_empty() {
                if self.history.len() == 48 {
                    self.history.pop_front();
                }
                self.history.push_back(s.clone());
                self.cursor = self.history.len();
                self.log(format!("> {s}"));
                return Some(s);
            }
        }
        None
    }
}
