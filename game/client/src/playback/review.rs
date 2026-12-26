//! Event browser for a recorded match. Only visible rows are laid out.
use super::{Page, stamp};
use bw_modes::Reason;
use bw_shared::{
    Level,
    replay::{Highlight, IndexJob, KeyMoment},
};
use egui::*;
use tide_ui::*;

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Filter {
    #[default]
    All,
    Rounds,
    Kills,
    Device,
}
impl Filter {
    fn accepts(self, e: &KeyMoment) -> bool {
        match self {
            Self::All => true,
            Self::Rounds => matches!(e, KeyMoment::Round { .. } | KeyMoment::Result { .. }),
            Self::Kills => matches!(e, KeyMoment::Kill { .. }),
            Self::Device => matches!(e, KeyMoment::Plant { .. } | KeyMoment::Defuse { .. }),
        }
    }
}
const BLUE: Color32 = Color32::from_rgb(133, 203, 250);
const GOLD: Color32 = Color32::from_rgb(250, 196, 84);
fn color(kind: &KeyMoment) -> Color32 {
    match kind {
        KeyMoment::Round { .. } => PAPER,
        KeyMoment::Kill { .. } => ORANGE,
        KeyMoment::Plant { .. } => GOLD,
        KeyMoment::Defuse { .. } => MINT,
        KeyMoment::Result { .. } => BLUE,
    }
}
fn describe(e: &KeyMoment, l: &Level) -> (&'static str, String) {
    let site = |s: u8| if s == 0 { "A" } else { "B" };
    match e {
        KeyMoment::Round { attack } => (
            "СТАРТ",
            format!("В атаке   /   {}", crate::match_ui::side(*attack)),
        ),
        KeyMoment::Kill {
            attacker,
            victim,
            weapon,
            head,
        } => (
            if *head {
                "В ГОЛОВУ"
            } else {
                "УСТРАНЕНИЕ"
            },
            format!(
                "{}    /    {}    /    {}",
                attacker, l.catalog[*weapon].name, victim
            ),
        ),
        KeyMoment::Plant { site: s } => {
            ("УСТАНОВКА", format!("Устройство на площадке {}", site(*s)))
        }
        KeyMoment::Defuse { site: s } => {
            ("ЗАЩИТА", format!("Обезврежено на площадке {}", site(*s)))
        }
        KeyMoment::Result { score, reason } => {
            let why = match reason {
                Some(Reason::Detonated) => "Устройство сработало",
                Some(Reason::Disarmed) => "Устройство обезврежено",
                Some(Reason::Elimination) => "Соперники устранены",
                Some(Reason::Timeout) => "Время истекло",
                Some(Reason::Draw) => "Ничья",
                Some(Reason::Score) => "Лимит очков",
                None => "Раунд завершён",
            };
            (
                "ИТОГ",
                format!("{} – {}     /     {why}", score[0], score[1]),
            )
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Jump {
    pub time: f32,
    pub camera: Option<usize>,
}
impl From<&Highlight> for Jump {
    fn from(m: &Highlight) -> Self {
        Self {
            time: m.start,
            camera: m.camera,
        }
    }
}

pub(super) struct Review {
    job: Option<IndexJob>,
    items: Vec<Highlight>,
    visible: Vec<usize>,
    filter: Filter,
    unavailable: bool,
    target: Option<Jump>,
}
impl Review {
    pub fn new(job: IndexJob) -> Self {
        Self {
            job: Some(job),
            items: vec![],
            visible: vec![],
            filter: Filter::All,
            unavailable: false,
            target: None,
        }
    }
    fn select(&mut self) {
        self.visible.clear();
        self.visible.extend(
            self.items
                .iter()
                .enumerate()
                .filter_map(|(i, m)| self.filter.accepts(&m.event).then_some(i)),
        );
    }
    pub fn update(&mut self) -> Option<Jump> {
        if let Some(res) = self.job.as_ref().and_then(|job| job.poll()) {
            self.job = None;
            match res {
                Ok(items) => {
                    tracing::info!(markers = items.len(), "replay index ready");
                    self.items = items;
                    self.select();
                }
                Err(e) => {
                    tracing::warn!("replay index: {e:#}");
                    self.unavailable = true;
                }
            }
        }
        self.target.take()
    }
    /// Round starts, half-time and rematches have their own sample.
    pub fn round(&self, time: f32, forward: bool) -> Option<f32> {
        let rounds = self
            .items
            .iter()
            .filter(|m| matches!(m.event, KeyMoment::Round { .. }));
        if forward {
            rounds.map(|m| m.time).find(|&s| s > time + 0.02)
        } else {
            rounds.rev().map(|m| m.time).find(|&s| s < time - 0.35)
        }
    }
    pub fn marks(&self, p: &Painter, r: Rect, duration: f32) {
        let mut occupied = -10.;
        // Bound drawing by screen width even on very long deathmatch files.
        for m in &self.items {
            if matches!(m.event, KeyMoment::Result { .. }) {
                continue;
            }
            let x = r.left() + r.width() * m.time / duration.max(0.001);
            if x < occupied + 2. && matches!(m.event, KeyMoment::Kill { .. }) {
                continue;
            }
            let half = if matches!(m.event, KeyMoment::Round { .. }) {
                6.
            } else {
                3.
            };
            let center = pos2(x, r.center().y);
            p.line_segment(
                [center - Vec2::Y * half, center + Vec2::Y * half],
                Stroke::new(2.0f32, color(&m.event)),
            );
            occupied = x;
        }
    }
    pub fn show(&mut self, ctx: &Context, l: &Level, time: f32, end: f32, page: &mut Page) {
        let screen = ctx.content_rect();
        let bg = ctx.layer_painter(LayerId::new(Order::Middle, Id::new("review-fog")));
        bg.rect_filled(screen, 0., Color32::from_black_alpha(91));
        let w = (screen.width() - 90.).clamp(460., 830.);
        let rows = ((screen.height() - 260.) / 37.).floor().clamp(4., 11.);
        let h = rows * 37. - 2.;
        Window::new("replay-events")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(Order::Foreground)
            .frame(Frame::window(&ctx.style()).inner_margin(21))
            .show(ctx, |ui| {
                ui.set_width(w);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(l.venue.key().to_uppercase()).font(title(30.)).color(MINT));
                    ui.label(RichText::new(" /   СОБЫТИЯ МАТЧА").font(title(28.)).color(PAPER));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("К повтору    T").clicked() {
                            *page = Page::Play;
                        }
                    });
                });
                self.track(ui, time, end);
                self.filters(ui, time, end);
                ui.separator();
                if let Some(jump) = self.list(ui, l, h, time) {
                    self.target = Some(jump);
                    *page = Page::Play;
                }
                ui.add_space(9.);
                ui.label(RichText::new("Выберите событие, чтобы увидеть, что ему предшествовало.    PgUp / PgDn   ·   Раунды").color(DIM));
            });
    }
    fn track(&mut self, ui: &mut Ui, time: f32, end: f32) {
        let w = ui.available_width();
        let (track, hit) = ui.allocate_exact_size(vec2(w, 37.), Sense::click_and_drag());
        let bar = Rect::from_center_size(track.center(), vec2(w - 4., 4.));
        let p = ui.painter_at(track);
        block(&p, bar, DIM.gamma_multiply(0.3));
        let head = bar.width() * time / end.max(0.001);
        block(
            &p,
            Rect::from_min_size(bar.min, vec2(head, bar.height())),
            MINT,
        );
        self.marks(&p, bar, end);
        p.circle_filled(bar.left_center() + vec2(head, 0.), 5., MINT);
        let at = |pos: Pos2| ((pos.x - bar.left()) / bar.width()).clamp(0., 1.) * end;
        if let Some(pt) = hit.hover_pos() {
            p.vline(pt.x, track.y_range(), (1., PAPER));
            hit.clone().on_hover_text(stamp(at(pt)));
        }
        if (hit.clicked() || hit.dragged())
            && let Some(pt) = hit.interact_pointer_pos()
        {
            self.target = Some(Jump {
                time: at(pt),
                camera: None,
            })
        }
    }
    fn filters(&mut self, ui: &mut Ui, time: f32, end: f32) {
        ui.horizontal(|ui| {
            let before = self.filter;
            for (title, f) in [
                ("Все", Filter::All),
                ("Раунды", Filter::Rounds),
                ("Устранения", Filter::Kills),
                ("Устройство", Filter::Device),
            ] {
                ui.selectable_value(&mut self.filter, f, title);
            }
            if before != self.filter {
                self.select()
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}   /   {}", stamp(time), stamp(end)))
                        .font(mono(14.))
                        .color(MINT),
                );
            });
        });
    }
    fn list(&self, ui: &mut Ui, l: &Level, h: f32, time: f32) -> Option<Jump> {
        if self.visible.is_empty() {
            let message = if self.job.is_some() {
                "Чтение событий…"
            } else if self.unavailable {
                "Не удалось прочитать запись"
            } else {
                "Нет событий этой категории"
            };
            ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
                ui.centered_and_justified(|ui| ui.weak(message));
            });
            return None;
        }
        let latest = self
            .visible
            .partition_point(|&i| self.items[i].time <= time)
            .checked_sub(1);
        ui.spacing_mut().item_spacing.y = 2.;
        let mut jump = None;
        ScrollArea::vertical()
            .id_salt(("replay-events", self.filter as u8))
            .max_height(h)
            .auto_shrink([false, false])
            .show_rows(ui, 35., self.visible.len(), |ui, range| {
                for idx in range {
                    let m = &self.items[self.visible[idx]];
                    if row(ui, l, m, idx, latest == Some(idx)) {
                        jump = Some(m.into());
                    }
                }
            });
        jump
    }
}

fn row(ui: &mut Ui, l: &Level, m: &Highlight, idx: usize, latest: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 35.), Sense::click());
    let p = ui.painter_at(r);
    let c = color(&m.event);
    if response.hovered() {
        block(&p, r, Color32::from_rgb(36, 77, 83));
    } else if latest {
        block(&p, r, Color32::from_rgb(25, 57, 65));
    } else if idx.is_multiple_of(2) {
        block(&p, r, glass(150));
    }
    let (kind, caption) = describe(&m.event, l);
    let at = |dx| r.left_center() + vec2(dx, 0.);
    text(
        &p,
        at(12.),
        Align2::LEFT_CENTER,
        stamp(m.time),
        mono(14.),
        PAPER,
    );
    text(
        &p,
        at(86.),
        Align2::LEFT_CENTER,
        format!("R{:02}", m.round),
        mono(13.),
        DIM,
    );
    p.rect_filled(Rect::from_center_size(at(132.), vec2(3., 17.)), 0., c);
    text(&p, at(144.), Align2::LEFT_CENTER, kind, title(16.), c);
    let caption_rect = Rect::from_min_max(r.min + vec2(264., 0.), r.max - vec2(33., 0.));
    let caption_size = p
        .with_clip_rect(caption_rect.intersect(p.clip_rect()))
        .text(
            caption_rect.left_center(),
            Align2::LEFT_CENTER,
            &caption,
            FontId::proportional(14.),
            PAPER,
        );
    p.arrow(r.right_center() - vec2(24., 0.), vec2(11., 0.), (1.4, c));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let clicked = response.clicked();
    if caption_size.width() > caption_rect.width() {
        response.on_hover_text(caption);
    }
    clicked
}
