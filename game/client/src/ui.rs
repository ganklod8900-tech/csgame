use super::{Prefs, content::Feedback};
use bw_shared::{Level, Player, Range};
use bw_weapons::Kind;
use egui::*;
use glam::Vec3;
use tide_profiler::Report;
use tide_renderer::{Preset, Settings, Stats};

pub use tide_ui::*;
pub fn radar_rect(unit: f32) -> Rect {
    Rect::from_min_size(pos2(24., 24.) * unit, vec2(160., 160.) * unit)
}
/// Keep names legible on the radar strip and marker without covering other HUD elements.
pub fn place_name(p: &Painter, r: Rect, name: &str, size: f32, color: Color32) {
    let layout = |size| p.layout_no_wrap(name.to_owned(), FontId::proportional(size), color);
    let mut galley = layout(size);
    if galley.size().x > r.width() {
        galley = layout((size * r.width() / galley.size().x).max(size * 0.78));
    }
    p.with_clip_rect(r).galley(
        pos2(r.left(), r.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}
/// The range shortcut and the score line share the first strip. A place
/// name always gets its own strip below it, in the range and in matches.
pub fn radar_strip(u: f32) -> Rect {
    Rect::from_min_size(pos2(24., 192.) * u, vec2(160., 27.) * u)
}
pub fn place(ctx: &Context, area: &str) {
    let u = crate::performance::scale(ctx.content_rect());
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let r = Rect::from_min_size(
        radar_strip(u).left_bottom() + vec2(0., 5.) * u,
        vec2(160., 25.) * u,
    );
    block(&p, r, glass(208));
    let at = r.left_center() + vec2(13., 0.) * u;
    p.circle_stroke(at, 4. * u, Stroke::new(1.4 * u, MINT));
    p.circle_filled(at, 1.25 * u, MINT);
    place_name(
        &p,
        Rect::from_min_max(r.min + vec2(25., 0.) * u, r.max - vec2(6., 0.) * u),
        area,
        13. * u,
        PAPER,
    );
}
pub fn radar_point(rect: Rect, point: Vec3) -> Pos2 {
    rect.center() + vec2(point.x, point.z) * 2.16 * (rect.width() / 160.)
}
pub fn radar(p: &Painter, r: Rect, level: &Level, me: &Player, allies: &[(Vec3, Color32)]) {
    let s = r.width() / 160.;
    let map = &level.world.map;
    let pt = |x: f32, z: f32| radar_point(r, Vec3::new(x, 0., z));
    block(p, r, glass(202));
    p.rect_stroke(
        r,
        3.,
        Stroke::new(1_f32, Color32::from_white_alpha(60)),
        StrokeKind::Inside,
    );
    for i in -3..=3 {
        let j = i as f32 * 10.;
        for ends in [[pt(j, -33.), pt(j, 33.)], [pt(-30., j), pt(30., j)]] {
            p.line_segment(ends, Stroke::new(0.65_f32, Color32::from_white_alpha(29)));
        }
    }
    for b in &map.solids {
        if b.center.y <= 0. || b.min().y > 2.1 {
            continue;
        }
        let rr = Rect::from_min_max(pt(b.min().x, b.min().z), pt(b.max().x, b.max().z));
        p.rect_filled(
            rr,
            0.,
            if b.size.y > 3. {
                Color32::from_rgb(69, 90, 99)
            } else {
                Color32::from_rgb(52, 71, 83)
            },
        );
    }
    for (i, site) in map.sites.iter().enumerate() {
        let pos = pt(site.center.x, site.center.z);
        let col = if i == 0 { MINT } else { ORANGE };
        p.circle_filled(pos, 10.5 * s, INK);
        p.circle_stroke(pos, 10.5 * s, Stroke::new(1_f32, col));
        text(
            p,
            pos,
            Align2::CENTER_CENTER,
            if i == 0 { "A" } else { "B" },
            title(17. * s),
            col,
        )
    }
    for (pos, col) in allies {
        p.circle_filled(pt(pos.x, pos.z), 2.9 * s, *col);
    }
    let at = pt(me.body.feet.x, me.body.feet.z);
    let dir = vec2(me.look.yaw.sin(), -me.look.yaw.cos());
    p.add(Shape::convex_polygon(
        vec![
            at + dir * 22. * s + dir.rot90() * 14. * s,
            at,
            at + dir * 22. * s - dir.rot90() * 14. * s,
        ],
        Color32::from_rgba_unmultiplied(103, 247, 211, 61),
        Stroke::NONE,
    ));
    p.circle_filled(at, 4. * s, MINT);
    p.line_segment([at, at + dir * 9. * s], Stroke::new(2_f32, MINT));
}
fn cross(
    p: &Painter,
    c: Pos2,
    u: f32,
    f: &Feedback,
    scoped: bool,
    reticle: &crate::sights::Reticle,
    spread: f32,
) {
    if scoped {
        let screen = p.clip_rect();
        let rad = screen.height().min(screen.width()) * 0.435;
        // Explicit radial mesh, so clipping never discards a very thick outer stroke.
        let mut mask = Mesh::default();
        const STEPS: u32 = 160;
        let bands = [
            (rad * 0.69, Color32::TRANSPARENT),
            (rad * 0.95, Color32::from_black_alpha(72)),
            (rad, Color32::from_black_alpha(190)),
            (rad + 1.2, Color32::from_rgb(16, 23, 28)),
            (rad + 3.6, Color32::from_rgb(35, 46, 50)),
            (rad + 4.8, Color32::from_rgb(5, 9, 12)),
            (screen.size().length(), Color32::from_rgb(3, 5, 8)),
        ];
        for i in 0..STEPS {
            let v = Vec2::angled(i as f32 * std::f32::consts::TAU / STEPS as f32);
            for (r, color) in bands {
                mask.colored_vertex(c + v * r, color);
            }
            let w = bands.len() as u32;
            for band in 0..w - 1 {
                let a = i * w + band;
                let b = (i + 1) % STEPS * w + band;
                mask.add_triangle(a, b, a + 1);
                mask.add_triangle(b, b + 1, a + 1);
            }
        }
        p.add(Shape::mesh(mask));
        for v in [Vec2::X, Vec2::Y] {
            p.line_segment([c - v * rad, c + v * rad], Stroke::new(1.25_f32, INK));
            for j in -5..=5 {
                if j != 0 {
                    let t = c + v * rad * (j as f32 * 0.14);
                    p.line_segment(
                        [t - v.rot90() * 3., t + v.rot90() * 3.],
                        Stroke::new(1_f32, INK),
                    );
                }
            }
        }
        p.circle_filled(c, 2., ORANGE);
    } else {
        reticle.paint(p, c, u, spread);
    }
    if f.hit > 0. {
        let col = if f.killed { ORANGE } else { PAPER };
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let v = vec2(x, y) * u;
                p.line_segment([c + v * 7., c + v * 13.], Stroke::new(2_f32, col));
            }
        }
        text(
            p,
            c + vec2(0., 26.) * u,
            Align2::CENTER_TOP,
            format!("{}{}", if f.killed { "×  " } else { "" }, f.damage),
            title(18. * u),
            col,
        );
    }
}
#[allow(clippy::too_many_arguments)]
pub fn hud(
    ctx: &Context,
    me: &Player,
    l: &Level,
    feedback: Option<&Feedback>,
    linking: bool,
    report: Option<Report>,
    stats: Stats,
    prefs: &Prefs,
    fov_y: f32,
    allies: &[(Vec3, Color32)],
) {
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let screen = ctx.content_rect();
    let u = crate::performance::scale(screen);
    let width = screen.width();
    let height = screen.height();
    let c = screen.center();
    let k = me.kit;
    let gun = k.gun();
    let spec = &l.catalog[gun.kind];
    if !linking && let Some(feedback) = feedback {
        let reticle = &prefs.reticle;
        cross(
            &p,
            c,
            u,
            feedback,
            k.zoom && gun.kind == Kind::Marksman,
            reticle,
            reticle.spread(me, l, height, fov_y),
        );
    }
    if feedback.is_some() && me.hurt > 0. {
        p.rect_stroke(
            screen,
            0.,
            Stroke::new(18. * u, ORANGE.gamma_multiply(me.hurt.min(1.))),
            StrokeKind::Inside,
        );
    }
    if !l.world.map.sites.is_empty() {
        radar(&p, radar_rect(u), l, me, allies);
    }
    let at = pos2(24. * u, height - 82. * u);
    block(&p, Rect::from_min_size(at, vec2(188., 58.) * u), glass(215));
    block(&p, Rect::from_min_size(at, vec2(4., 58.) * u), MINT);
    let add = |x, y| at + vec2(x, y) * u;
    let col = if me.hp <= 30 { ORANGE } else { MINT };
    p.line_segment([add(17., 25.), add(33., 25.)], Stroke::new(4. * u, col));
    p.line_segment([add(25., 17.), add(25., 33.)], Stroke::new(4. * u, col));
    text(
        &p,
        add(42., 25.),
        Align2::LEFT_CENTER,
        me.hp,
        title(37. * u),
        PAPER,
    );
    for i in 0..10 {
        block(
            &p,
            Rect::from_min_size(add(16. + i as f32 * 7.7, 46.), vec2(6., 3.) * u),
            if me.hp as usize > i * 10 {
                col
            } else {
                DIM.gamma_multiply(0.35)
            },
        );
    }
    p.line_segment(
        [add(101., 10.), add(101., 48.)],
        Stroke::new(1_f32, Color32::from_white_alpha(50)),
    );
    text(
        &p,
        add(116., 18.),
        Align2::LEFT_CENTER,
        "ARMOR",
        mono(11. * u),
        DIM,
    );
    text(
        &p,
        add(116., 37.),
        Align2::LEFT_CENTER,
        me.armor,
        title(24. * u),
        PAPER,
    );
    let at = pos2(width - 242. * u, height - 82. * u);
    block(&p, Rect::from_min_size(at, vec2(218., 58.) * u), glass(215));
    let add = |x, y| at + vec2(x, y) * u;
    text(
        &p,
        add(15., 20.),
        Align2::LEFT_CENTER,
        spec.name.to_uppercase(),
        title(20. * u),
        PAPER,
    );
    text(
        &p,
        add(15., 40.),
        Align2::LEFT_CENTER,
        if k.reload > 0. {
            "RELOAD"
        } else if spec.full_auto {
            "AUTO"
        } else {
            "SINGLE"
        },
        mono(11.5 * u),
        MINT,
    );
    if gun.kind != Kind::Blade {
        text(
            &p,
            add(148., 26.),
            Align2::RIGHT_CENTER,
            format!("{:02}", gun.ammo),
            title(42. * u),
            if gun.ammo < 5 { ORANGE } else { PAPER },
        );
        text(
            &p,
            add(201., 29.),
            Align2::RIGHT_CENTER,
            format!("/ {}", gun.reserve),
            mono(14. * u),
            DIM,
        );
        let ratio = if k.reload > 0. {
            1. - k.reload / k.reload_length(spec)
        } else {
            gun.ammo as f32 / spec.clip as f32
        };
        block(
            &p,
            Rect::from_min_size(add(104., 48.), vec2(98. * ratio, 3.) * u),
            MINT,
        );
    }
    let Some(report) = report else { return };
    let tr = pos2(width - 24. * u, 24. * u);
    let rect = Rect::from_min_max(tr - vec2(113. * u, 0.), tr + vec2(0., 27. * u));
    block(&p, rect, glass(191));
    text(
        &p,
        rect.center(),
        Align2::CENTER_CENTER,
        if report.frames > 0 {
            format!("{:.1} FPS", report.fps)
        } else {
            "— FPS".into()
        },
        mono(13. * u),
        PAPER,
    );
    if prefs.profile {
        crate::performance::render(&p, screen.right(), u, report, stats);
    }
}
pub fn range(ctx: &Context, r: &Range, l: &Level) {
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let screen = ctx.content_rect();
    let u = crate::performance::scale(screen);
    let center = pos2(screen.center().x, 44. * u);
    let rect = Rect::from_center_size(center, vec2(337., 40.) * u);
    block(&p, rect, glass(211));
    logo(&p, rect.min + vec2(10., 8.) * u, 25. * u, MINT);
    text(
        &p,
        center - vec2(125., 0.) * u,
        Align2::LEFT_CENTER,
        format!(
            "{}  /  RANGE",
            l.world
                .map
                .name
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_uppercase()
        ),
        title(18. * u),
        PAPER,
    );
    text(
        &p,
        rect.right_center() - vec2(13., 0.) * u,
        Align2::RIGHT_CENTER,
        format!("{}   /   {}  KILLS", r.shots, r.kills),
        mono(12. * u),
        MINT,
    );
    for (i, &(hp, _)) in r.targets.iter().enumerate() {
        if hp == 0 {
            let center = r.stand(i) + Vec3::Y * 1.8;
            if center.distance(r.player.body.eye()) < 2. {
                text(
                    &p,
                    screen.center() + vec2(0., 100.),
                    Align2::CENTER_CENTER,
                    "RESET",
                    mono(12.),
                    DIM,
                )
            }
        }
    }
    let rr = radar_strip(u);
    block(&p, rr, glass(192));
    text(
        &p,
        rr.center(),
        Align2::CENTER_CENTER,
        "B  /  АРСЕНАЛ",
        FontId::proportional(12. * u),
        PAPER,
    );
}
use super::Page;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    #[default]
    Video,
    Aim,
    Keys,
    Audio,
}

pub fn settings_tabs(ui: &mut Ui, p: &mut Prefs) {
    if let Some(message) = p.temporary {
        ui.colored_label(ORANGE, message);
    }
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (SettingsTab::Video, "Графика"),
            (SettingsTab::Aim, "Прицел"),
            (SettingsTab::Keys, "Кнопки"),
            (SettingsTab::Audio, "Звук"),
        ] {
            ui.selectable_value(&mut p.settings_tab, tab, RichText::new(label).strong());
        }
    });
    ui.separator();
}

pub fn quality(ui: &mut Ui, p: &mut Prefs) {
    match p.settings_tab {
        SettingsTab::Video => video(ui, p),
        SettingsTab::Audio => audio(ui, p),
        SettingsTab::Aim => p.reticle.panel(ui),
        SettingsTab::Keys => p.controls.panel(ui),
    }
}

fn video(ui: &mut Ui, p: &mut Prefs) {
    ui.horizontal_wrapped(|ui| {
        for level in Preset::ALL {
            if ui
                .selectable_label(p.graphics.preset == level, format!("{level:?}"))
                .clicked()
            {
                p.graphics = Settings {
                    vsync: p.graphics.vsync,
                    exposure: p.graphics.exposure,
                    ..Settings::preset(level)
                };
            }
        }
    });
    Grid::new("quality").num_columns(2).show(ui, |ui| {
        ui.checkbox(&mut p.graphics.aa, "Сглаживание FXAA");
        ui.checkbox(&mut p.graphics.ao, "Контактные тени SSAO");
        ui.end_row();
        ui.checkbox(&mut p.graphics.gpu_culling, "Отсечение на GPU");
        ui.checkbox(&mut p.graphics.cache_shadows, "Кэш теней");
        ui.end_row();
        ui.checkbox(&mut p.graphics.reflections, "Отражения SSR");
        ui.checkbox(&mut p.graphics.bloom, "Свечение");
        ui.end_row();
        ui.checkbox(&mut p.graphics.vsync, "Вертикальная синхронизация");
        ui.checkbox(&mut p.profile, "Профайлер  ·  F3");
        ui.end_row();
        ui.checkbox(&mut p.fullscreen, "На весь экран   ·   F11");
        ui.end_row();
    });
    ui.add(Slider::new(&mut p.graphics.exposure, 0.4..=1.6).text("Экспозиция"));
    ui.add(Slider::new(&mut p.fov, 54.0..=96.0).text("Поле зрения по вертикали"));
    ui.separator();
    ui.add(Slider::new(&mut p.sensitivity, 0.1..=7.).text("Чувствительность"));
}

fn audio(ui: &mut Ui, p: &mut Prefs) {
    let a = &mut p.audio;
    for (label, val) in [
        ("Общая", &mut a.master),
        ("Выстрелы и эффекты", &mut a.effects),
        ("Шаги", &mut a.steps),
        ("Окружение", &mut a.ambience),
        ("Сигналы", &mut a.cues),
        ("Голоса отряда", &mut a.radio),
    ] {
        ui.add(Slider::new(val, 0.0..=1.).text(label));
    }
    ui.checkbox(&mut a.headphones, "Наушники   ·   HRTF   /   MIT KEMAR");
    ui.checkbox(
        &mut p.microphone,
        "Микрофон   ·   говорить с отрядом, удерживая K",
    );
    ui.weak("В командной игре голос передаётся через сервер без шифрования.");
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum MenuKind {
    Game,
    Replay,
    Trial,
}
pub fn menu(
    ctx: &Context,
    page: &mut Page,
    prefs: &mut Prefs,
    quit: &mut bool,
    level: &Level,
    equip: &mut Option<Kind>,
    kind: MenuKind,
) {
    if *page == Page::Play {
        return;
    }
    let bg = ctx.layer_painter(LayerId::new(Order::Middle, Id::new("scrim")));
    bg.rect_filled(ctx.content_rect(), 0., glass(135));
    let window = Window::new("breakwater").id(Id::new(("game-menu", std::mem::discriminant(page))));
    let window = if *page == Page::Settings {
        window.default_size(vec2(
            478.,
            (ctx.content_rect().height() - 42.).clamp(260., 780.),
        ))
    } else {
        window
    };
    window
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.set_min_width(if *page == Page::Pause { 314. } else { 478. });
            Frame::new().inner_margin(15).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("BREAKWATER").font(title(30.)).color(MINT));
                    ui.label(
                        RichText::new(match page {
                            Page::Pause => " /  Пауза",
                            Page::Settings => " /  Настройки",
                            _ => " /  Арсенал",
                        })
                        .size(18.),
                    );
                });
                ui.separator();
                match page {
                    Page::Pause => {
                        if ui.button("Продолжить     ESC").clicked() {
                            *page = Page::Play
                        }
                        if kind == MenuKind::Game && ui.button("Арсенал     B").clicked() {
                            *page = Page::Arsenal
                        }
                        if ui.button("Настройки     F2").clicked() {
                            *page = Page::Settings
                        }
                        if ui.button("В главное меню").clicked() {
                            *page = Page::Home
                        }
                        if ui.button("Выйти из игры").clicked() {
                            *quit = true
                        }
                        ui.separator();
                        use crate::controls::Action;
                        let key = |action| prefs.controls.label(action);
                        if kind == MenuKind::Trial {
                            ui.label("Позиция и оружие закреплены до конца серии.");
                            ui.label(format!(
                                "{}  ·  Огонь       {}  ·  Прицел",
                                key(Action::Fire),
                                key(Action::Aim)
                            ));
                            ui.label(format!("{}  ·  Перезарядка", key(Action::Reload)));
                        } else if kind == MenuKind::Replay {
                            ui.label("Пробел  ·  Пуск и пауза");
                            ui.label("Влево и вправо  ·  Шаг 5 секунд");
                            ui.label("Вверх и вниз  ·  Скорость повтора");
                            ui.label("V  ·  Сменить игрока");
                            ui.label("Home / End  ·  Начало и конец записи");
                            ui.label("T   ·   События     PgUp / PgDn   ·   Раунды");
                        } else {
                            ui.label(format!(
                                "{}  ·  Реле       Tab  ·  Счёт       Enter  ·  Чат",
                                key(Action::Use)
                            ));
                            ui.label(format!(
                                "{}  {}  {}  {}  ·  Движение",
                                key(Action::Forward),
                                key(Action::Left),
                                key(Action::Back),
                                key(Action::Right)
                            ));
                            ui.label(format!(
                                "{}  ·  Тихий шаг       {}  ·  Присесть",
                                key(Action::Walk),
                                key(Action::Crouch)
                            ));
                            ui.label(format!(
                                "{}  ·  Огонь       {}  ·  Прицел",
                                key(Action::Fire),
                                key(Action::Aim)
                            ));
                            ui.label(format!(
                                "{}  ·  Перезарядка       {}  ·  Осмотр",
                                key(Action::Reload),
                                key(Action::Inspect)
                            ));
                            ui.label(format!(
                                "{}  {}  {}  {}  ·  Смена оружия",
                                key(Action::Primary),
                                key(Action::Pistol),
                                key(Action::Knife),
                                key(Action::Grenade)
                            ));
                        }
                    }
                    Page::Settings => {
                        // Only the contents scroll. Keep the tabs and Apply in place
                        // when switching between short panels and the long key list.
                        let header = ui.cursor().top();
                        settings_tabs(ui, prefs);
                        let tabs_height = ui.cursor().top() - header;
                        let height =
                            (ctx.content_rect().height() - 168. - tabs_height).clamp(120., 610.);
                        ScrollArea::vertical()
                            .id_salt(("game-settings", prefs.settings_tab))
                            .max_height(height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| quality(ui, prefs));
                        if ui.button("Применить    ESC").clicked() {
                            *page = Page::Play
                        }
                    }
                    Page::Arsenal => {
                        for spec in &level.catalog.0 {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized(
                                        [143., 29.],
                                        Button::new(RichText::new(&spec.name).font(title(18.))),
                                    )
                                    .clicked()
                                {
                                    *equip = Some(spec.kind);
                                    *page = Page::Play
                                }
                                ui.label(format!(
                                    "{}   ·   {} ед. урона   ·   {} в магазине",
                                    [
                                        "Винтовка",
                                        "Пистолет",
                                        "Снайперская",
                                        "ПП",
                                        "Дробовик",
                                        "Нож",
                                        "Дымовая",
                                        "Импульсная"
                                    ][spec.kind.index()],
                                    spec.damage,
                                    spec.clip
                                ));
                            });
                        }
                        if ui.button("Закрыть    B").clicked() {
                            *page = Page::Play
                        }
                    }
                    _ => {}
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Hit-test the same labels the user sees, including the scroll clip.
    #[test]
    fn aim_keys_sound_and_apply_remain_clickable_in_small_windows() {
        let path = Path::new("../../assets");
        let level = Level::load(path).unwrap();
        for (w, h) in [
            (640f32, 360f32),
            (800., 450.),
            (1024., 576.),
            (1024., 768.),
            (1920., 1080.),
        ] {
            let zoom = (w / 1030.).min(h / 645.).clamp(0.5, 1.55);
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(w, h) / zoom);
            let ctx = Context::default();
            configure(&ctx, path).unwrap();
            let mut page = Page::Settings;
            let mut prefs = Prefs::default();
            let mut now = 0.;
            let mut draw = |events: Vec<Event>| {
                now += 1. / 30.;
                let out = ctx.run(
                    RawInput {
                        time: Some(now),
                        screen_rect: Some(rect),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        menu(
                            ui,
                            &mut page,
                            &mut prefs,
                            &mut false,
                            &level,
                            &mut None,
                            MenuKind::Game,
                        )
                    },
                );
                let names = [
                    "Звук",
                    "Микрофон",
                    "Применить",
                    "Прицел",
                    "Т-образный",
                    "Кнопки",
                    "Основная",
                    "BREAKWATER",
                ];
                let mut labels = [None; 8];
                for shape in out.shapes {
                    if let Shape::Text(t) = shape.shape {
                        let bounds = Rect::from_min_size(t.pos, t.galley.size());
                        if rect
                            .intersect(shape.clip_rect)
                            .expand(1.)
                            .contains_rect(bounds)
                        {
                            for (i, s) in names.iter().enumerate() {
                                if t.galley.text().split_whitespace().next() == Some(*s) {
                                    labels[i] = Some(bounds.center())
                                }
                            }
                        }
                    }
                }
                labels
            };
            let click = |pos: Pos2| {
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::default(),
                    },
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::default(),
                    },
                ]
            };
            for _ in 0..5 {
                draw(vec![]);
            }
            let original = draw(vec![]);
            let title = original[7].expect("Visible header");
            let tabs = original[3].expect("Visible tabs");
            assert!(
                tabs.y - title.y >= 32.,
                "Title {title:?} overlaps tabs {tabs:?} in {w}x{h}"
            );
            for (tab, content) in [(3, 4), (5, 6)] {
                let pos =
                    draw(vec![])[tab].unwrap_or_else(|| panic!("Tab {tab} hidden in {w}x{h}"));
                draw(vec![Event::PointerMoved(pos)]);
                draw(click(pos));
                for _ in 0..12 {
                    draw(vec![]);
                }
                assert!(
                    draw(vec![])[content].is_some(),
                    "Panel {tab} hidden in {w}x{h}"
                );
            }
            // Switching tabs must still work when scrolled to the final binding.
            draw(vec![
                Event::PointerMoved(rect.center()),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., -1200.),
                    modifiers: Modifiers::default(),
                },
            ]);
            for _ in 0..18 {
                draw(vec![]);
            }
            let scrolled = draw(vec![]);
            assert!(scrolled[6].is_none(), "Bindings did not scroll at {w}x{h}");
            for i in [0, 2, 3, 5] {
                let fixed = original[i].unwrap();
                let after = scrolled[i].unwrap();
                assert!(
                    fixed.distance(after) < 1.1,
                    "Label {i} moved {fixed:?} -> {after:?} in {w}x{h}"
                );
            }
            let sound = scrolled[0].unwrap_or_else(|| panic!("Sound hidden in {w}x{h}"));
            draw(vec![Event::PointerMoved(sound)]);
            draw(click(sound));
            for _ in 0..12 {
                draw(vec![]);
            }
            draw(vec![
                Event::PointerMoved(rect.center()),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0., -1200.),
                    modifiers: Modifiers::default(),
                },
            ]);
            for _ in 0..18 {
                draw(vec![]);
            }
            let labels = draw(vec![]);
            let mic = labels[1].unwrap_or_else(|| panic!("Microphone hidden in {w}x{h}"));
            draw(vec![Event::PointerMoved(mic)]);
            draw(click(mic));
            let apply = labels[2].unwrap_or_else(|| panic!("Cannot apply in {w}x{h}"));
            draw(vec![Event::PointerMoved(apply)]);
            draw(click(apply));
            assert!(prefs.microphone, "Failed to opt in in {w}x{h}");
            assert_eq!(page, Page::Play);
        }
    }
}
