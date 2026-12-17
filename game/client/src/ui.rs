use super::{Prefs, content::Feedback};
use anyhow::Result;
use bw_shared::{Level, Player, Range};
use bw_weapons::Kind;
use egui::*;
use glam::Vec3;
use std::path::Path;
use tide_profiler::Report;
use tide_renderer::{Preset, Settings, Stats};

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
pub fn radar(p: &Painter, r: Rect, level: &Level, me: &Player, allies: &[(Vec3, Color32)]) {
    let s = r.width() / 160.;
    let map = &level.world.map;
    let pt = |x: f32, z: f32| r.center() + vec2(x, z) * 2.16 * s;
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
pub fn cross(p: &Painter, c: Pos2, u: f32, f: &Feedback, scoped: bool) {
    if scoped {
        let screen = p.clip_rect();
        let rad = screen.height() * 0.435;
        p.circle_stroke(
            c,
            rad + screen.width() * 0.53,
            Stroke::new(screen.width() * 1.06, Color32::BLACK),
        );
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
        for v in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            let seg = [c + v * 4.2 * u, c + v * 10.2 * u];
            p.line_segment(seg, Stroke::new(3.35 * u, glass(204)));
            p.line_segment(seg, Stroke::new(1.66 * u, MINT));
        }
        p.circle_filled(c, 1.28 * u, PAPER);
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
    feedback: &Feedback,
    report: Report,
    stats: Stats,
    profile: bool,
    allies: &[(Vec3, Color32)],
) {
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let screen = ctx.content_rect();
    let u = (screen.height() / 800.).clamp(0.72, 1.85);
    let width = screen.width();
    let height = screen.height();
    let c = screen.center();
    let k = me.kit;
    let gun = k.gun();
    let spec = &l.catalog[gun.kind];
    cross(&p, c, u, feedback, k.zoom && gun.kind == Kind::Marksman);
    if me.hurt > 0. {
        p.rect_stroke(
            screen,
            0.,
            Stroke::new(18. * u, ORANGE.gamma_multiply(me.hurt.min(1.))),
            StrokeKind::Inside,
        );
    }
    radar(
        &p,
        Rect::from_min_size(pos2(24., 24.) * u, vec2(160., 160.) * u),
        l,
        me,
        allies,
    );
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
    if profile {
        let low = |f: Option<f32>| f.map_or("—".into(), |x| format!("{x:.1}"));
        let text1 = format!(
            "FRAME    {:5.2} ms\nCPU      {:5.2} ms\nGPU      {} ms\n1% LOW   {}\n.1% LOW  {}\nDRAWS    {}\nCULLED   {}\nRAM      {} MiB\nMESHES   {:.1} MiB",
            report.mean_ms,
            report.cpu_ms,
            low(report.gpu_ms),
            low(report.low_1),
            low(report.low_01),
            stats.calls,
            stats.culled,
            report.ram_mib.map_or("—".into(), |x| x.to_string()),
            stats.mesh_bytes as f32 / 1048576.
        );
        let r = Rect::from_min_max(tr + vec2(-196., 32.) * u, tr + vec2(0., 223.) * u);
        block(&p, r, glass(225));
        text(
            &p,
            r.min + vec2(12., 12.) * u,
            Align2::LEFT_TOP,
            text1,
            mono(14. * u),
            PAPER,
        )
    }
}
pub fn range(ctx: &Context, r: &Range, l: &Level) {
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let screen = ctx.content_rect();
    let u = (screen.height() / 800.).clamp(0.72, 1.85);
    let center = pos2(screen.center().x, 44. * u);
    let rect = Rect::from_center_size(center, vec2(337., 40.) * u);
    block(&p, rect, glass(211));
    logo(&p, rect.min + vec2(10., 8.) * u, 25. * u, MINT);
    text(
        &p,
        center - vec2(125., 0.) * u,
        Align2::LEFT_CENTER,
        "CALDERA  /  RANGE",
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
            let center = l.world.map.targets[i] + Vec3::Y * 1.8;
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
    let rr = Rect::from_min_size(pos2(24., 191.) * u, vec2(160., 26.) * u);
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
pub fn quality(ui: &mut Ui, p: &mut Prefs) {
    ui.label(RichText::new("ГРАФИКА").color(MINT));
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
        ui.checkbox(&mut p.graphics.reflections, "Отражения SSR");
        ui.checkbox(&mut p.graphics.bloom, "Свечение");
        ui.end_row();
        ui.checkbox(&mut p.graphics.vsync, "Вертикальная синхронизация");
        ui.checkbox(&mut p.profile, "Профайлер  ·  F3");
        ui.end_row();
    });
    ui.add(Slider::new(&mut p.graphics.exposure, 0.4..=1.6).text("Экспозиция"));
    ui.add(Slider::new(&mut p.fov, 54.0..=96.0).text("Поле зрения по вертикали"));
    ui.separator();
    ui.add(Slider::new(&mut p.sensitivity, 0.1..=7.).text("Чувствительность"));
    ui.collapsing("Звук", |ui| {
        let a = &mut p.audio;
        for (label, val) in [
            ("Общая", &mut a.master),
            ("Выстрелы и эффекты", &mut a.effects),
            ("Шаги", &mut a.steps),
            ("Окружение", &mut a.ambience),
            ("Сигналы", &mut a.cues),
        ] {
            ui.add(Slider::new(val, 0.0..=1.).text(label));
        }
        ui.checkbox(&mut a.headphones, "Наушники   ·   HRTF   /   MIT KEMAR");
    });
}
pub fn menu(
    ctx: &Context,
    page: &mut Page,
    prefs: &mut Prefs,
    quit: &mut bool,
    level: &Level,
    equip: &mut Option<Kind>,
) {
    if *page == Page::Play {
        return;
    }
    let bg = ctx.layer_painter(LayerId::new(Order::Middle, Id::new("scrim")));
    bg.rect_filled(ctx.content_rect(), 0., glass(135));
    Window::new("breakwater")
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
                        if ui.button("Арсенал     B").clicked() {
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
                        ui.label("E  ·  Реле       Tab  ·  Счёт       Enter  ·  Чат");
                        ui.label("WASD  ·  Движение       Shift  ·  Тихий шаг");
                        ui.label("ЛКМ  ·  Огонь       ПКМ  ·  Прицел");
                        ui.label("R  ·  Перезарядка       F  ·  Осмотр");
                        ui.label("1–4  ·  Смена оружия       C  ·  Присесть");
                    }
                    Page::Settings => {
                        quality(ui, prefs);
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
