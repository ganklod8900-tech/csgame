use crate::{Page, ui::*};
use bw_modes::{Mode, Phase};
use bw_session::{Live, View};
use bw_shared::{
    Event, Level,
    arena::Purchase,
    wire::{Action, Notice},
};
use egui::*;
use std::collections::VecDeque;

#[derive(Default)]
pub struct Log {
    pub feed: VecDeque<(String, f32)>,
    pub chat: VecDeque<(String, f32)>,
    pub input: String,
    pub message: String,
    pub timer: f32,
    report: Option<(u8, String)>,
}
impl Log {
    pub fn alert(&mut self, line: impl Into<String>) {
        self.message = line.into();
        self.timer = 2.1;
    }
    pub fn add(&mut self, n: &Notice, view: &View, now: f32, l: &Level) {
        let name = |id: u8| {
            view.frame
                .players
                .get(id as usize)
                .map_or("?", |p| p.name.as_str())
        };
        match n {
            Notice::Event(Event::Kill {
                source,
                victim,
                kind,
                head,
            }) => {
                if self.feed.len() >= 5 {
                    self.feed.pop_front();
                }
                self.feed.push_back((
                    format!(
                        "{}   /  {}{}  /   {}",
                        name(*source),
                        l.catalog[*kind].name,
                        if *head { "  +" } else { "" },
                        name(*victim)
                    ),
                    now,
                ));
            }
            Notice::Line { from, text } => {
                if self.chat.len() >= 5 {
                    self.chat.pop_front();
                }
                self.chat
                    .push_back((format!("{}   {}", from.map_or("SERVER", name), text), now));
            }
            Notice::Purchase { ok } => self.alert(if *ok {
                "Снаряжение выдано"
            } else {
                "Покупка недоступна"
            }),
            Notice::Event(Event::Plant { .. }) => self.alert("Устройство установлено"),
            Notice::Event(Event::Defuse { .. }) => self.alert("Устройство отключено"),
            _ => {}
        }
    }
}
pub fn mode_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Relay => "Релейная операция",
        Mode::Deathmatch => "Каждый за себя",
        Mode::TeamDeathmatch => "Командный бой",
        Mode::Training => "Полигон",
    }
}
pub fn side(i: u8) -> &'static str {
    if i == 0 { "SOUNDER" } else { "CINDER" }
}
pub fn color(i: u8) -> Color32 {
    if i == 0 { MINT } else { ORANGE }
}
#[allow(clippy::too_many_arguments)]
pub fn overlay(
    ctx: &Context,
    v: &View,
    l: &Level,
    log: &mut Log,
    now: f32,
    board: bool,
    prefs: &crate::Prefs,
    live: Option<&Live>,
    page: &mut Page,
) {
    let frame = &v.frame;
    let status = &frame.status;
    let me = &frame.players[v.id];
    let solo = v.rules.mode == Mode::Deathmatch;
    let screen = ctx.content_rect();
    let u = crate::performance::scale(screen);
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
    let c = pos2(screen.center().x, 45. * u);
    let r = Rect::from_center_size(c, vec2(326., 44.) * u);
    block(&p, r, glass(216));
    let timer = status.remaining.ceil() as u32;
    text(
        &p,
        c,
        Align2::CENTER_CENTER,
        format!("{:02}:{:02}", timer / 60, timer % 60),
        title(31. * u),
        if timer <= 10 || status.phase == Phase::Armed {
            ORANGE
        } else {
            PAPER
        },
    );
    if solo {
        for (x, label, value, col) in [
            (-110., "ВЫ", me.kills, MINT),
            (110., "ЛИДЕР", status.score[0], ORANGE),
        ] {
            let half = c + vec2(x, 0.) * u;
            text(
                &p,
                half + vec2(-15., 0.) * u,
                Align2::CENTER_CENTER,
                label,
                title(15. * u),
                col,
            );
            text(
                &p,
                half + vec2(27., 0.) * u,
                Align2::CENTER_CENTER,
                value,
                title(26. * u),
                PAPER,
            );
        }
    } else {
        for t in 0..2 {
            let sign = t as f32 * 2. - 1.;
            let col = color(t);
            text(
                &p,
                c + vec2(sign * 65. * u, 0.),
                Align2::CENTER_CENTER,
                status.score[t as usize],
                title(29. * u),
                col,
            );
            let alive = frame
                .players
                .iter()
                .filter(|p| p.side == t && p.alive())
                .count();
            for j in 0..5 {
                let pt = c + vec2(sign * (92. + j as f32 * 13.), 0.) * u;
                block(
                    &p,
                    Rect::from_center_size(pt, vec2(8., 17.) * u),
                    if j < alive {
                        col
                    } else {
                        DIM.gamma_multiply(0.24)
                    },
                );
            }
        }
    }
    let line = match status.phase {
        _ if v.waiting_for > 0 => format!("ОЖИДАНИЕ ИГРОКОВ   /   НЕ ХВАТАЕТ {}", v.waiting_for),
        Phase::Buy if live.is_none() => format!("ПОДГОТОВКА   /   РАУНД {:02}", status.round),
        Phase::Buy if v.rules.mode != Mode::Relay => "СТАРТ   /   B  ВЫБОР ОРУЖИЯ".to_owned(),
        Phase::Buy => format!("ПОДГОТОВКА  ·  B  МАГАЗИН  /  {} ¤", me.credits),
        Phase::Armed => format!(
            "УСТРОЙСТВО   /   {}",
            if status.site == 0 { "A" } else { "B" }
        ),
        Phase::Live if v.rules.mode == Mode::Relay => format!(
            "РАУНД  {:02}   /   {}",
            status.round,
            if status.attack == me.side {
                "АТАКА"
            } else {
                "ЗАЩИТА"
            }
        ),
        Phase::Live => format!(
            "{}   /   ДО {}",
            mode_label(v.rules.mode).to_uppercase(),
            v.rules.limit
        ),
        _ if solo => frame
            .solo_winner()
            .map_or_else(|| "НИЧЬЯ".into(), |p| format!("ПОБЕДА  /  {}", p.name)),
        _ => status
            .victor
            .map_or_else(|| "НИЧЬЯ".into(), |i| format!("ПОБЕДА  /  {}", side(i))),
    };
    let pad = Rect::from_center_size(c + vec2(0., 38.) * u, vec2(285., 25.) * u);
    block(&p, pad, glass(184));
    text(
        &p,
        pad.center(),
        Align2::CENTER_CENTER,
        line,
        FontId::proportional(12. * u),
        PAPER,
    );
    if status.phase == Phase::Buy
        && status.round == 1
        && live.is_some()
        && !solo
        && !board
        && *page == Page::Play
    {
        use crate::controls::Action;
        let hint = Rect::from_center_size(c + vec2(0., 67.) * u, vec2(285., 25.) * u);
        block(&p, hint, glass(178));
        for (x, action, label, tint) in [
            (-69., Action::Rally, "Сбор", MINT),
            (69., Action::Danger, "Опасно", ORANGE),
        ] {
            text(
                &p,
                hint.center() + vec2(x, 0.) * u,
                Align2::CENTER_CENTER,
                format!("{}   ·   {label}", prefs.controls.label(action)),
                FontId::proportional(12.5 * u),
                tint,
            );
        }
    }
    let corner = pos2(24., 192.) * u;
    let r = Rect::from_min_size(corner, vec2(160., 27.) * u);
    block(&p, r, glass(195));
    text(
        &p,
        r.center(),
        Align2::CENTER_CENTER,
        if solo {
            format!(
                "МЕСТО   {}  /  {}",
                1 + frame.players.iter().filter(|p| p.kills > me.kills).count(),
                frame.players.iter().filter(|p| !p.name.is_empty()).count()
            )
        } else if v.rules.mode == Mode::Relay {
            format!("{}    /   {} ¤", side(me.side), me.credits)
        } else {
            side(me.side).to_owned()
        },
        mono(11. * u),
        if solo { MINT } else { color(me.side) },
    );
    let feed_y = if prefs.profile {
        crate::performance::network(&p, screen.right(), u, v, live)
    } else {
        66.
    };

    if status.actor == Some(me.id) {
        let reset = status.phase == Phase::Armed;
        let label = if reset {
            "ОБЕЗВРЕЖИВАНИЕ"
        } else {
            "УСТАНОВКА"
        };
        let accent = if reset { ORANGE } else { MINT };
        let percent = status.progress.clamp(0., 1.);
        let plate =
            Rect::from_center_size(screen.center() - vec2(0., 65.) * u, vec2(242., 38.) * u);
        block(&p, plate, glass(224));
        let at = plate.left_center();
        text(
            &p,
            at + vec2(12., -1.) * u,
            Align2::LEFT_CENTER,
            label,
            title(15. * u),
            PAPER,
        );
        text(
            &p,
            plate.right_center() - vec2(11., 1.) * u,
            Align2::RIGHT_CENTER,
            format!("{:02}%", (percent * 100.) as u32),
            mono(15. * u),
            accent,
        );
        let start = plate.left_bottom() - vec2(0., 3.) * u;
        block(
            &p,
            Rect::from_min_size(start, vec2(plate.width() * percent, 3. * u)),
            accent,
        );
    } else if live.is_some() && frame.can_interact(l, v.id) && v.rules.mode == Mode::Relay {
        let key = prefs.controls.label(crate::controls::Action::Use);
        let r = Rect::from_center_size(screen.center() + vec2(0., 102.) * u, vec2(308., 32.) * u);
        block(&p, r, glass(211));
        text(
            &p,
            r.center(),
            Align2::CENTER_CENTER,
            if status.phase == Phase::Armed {
                format!("Удерживай {key}  ·  Обезвредить")
            } else {
                format!("Удерживай {key}  ·  Установить")
            },
            FontId::proportional(15. * u),
            PAPER,
        );
    }
    if live.is_some() && !me.alive() {
        text(
            &p,
            screen.center() + vec2(0., 140.) * u,
            Align2::CENTER_CENTER,
            if v.rules.mode == Mode::Relay {
                let watching = frame.camera(v.rules.mode, v.id);
                if watching == v.id {
                    "ОЖИДАНИЕ РАУНДА".to_owned()
                } else {
                    format!("НАБЛЮДЕНИЕ  /  {}", frame.players[watching].name)
                }
            } else {
                format!(
                    "ВОЗРОЖДЕНИЕ  /  {:.1}",
                    (v.rules.respawn - me.dead_time).max(0.)
                )
            },
            FontId::proportional(17. * u),
            PAPER,
        );
    }
    for (i, (s, _)) in log
        .feed
        .iter()
        .rev()
        .filter(|(_, at)| now - at < 5.8)
        .enumerate()
    {
        let pos = pos2(screen.right() - 24. * u, (feed_y + 33. * i as f32) * u);
        let font = FontId::proportional(13. * u);
        let galley = p.layout_no_wrap(s.clone(), font, PAPER);
        let r = Rect::from_min_max(
            pos - vec2(galley.size().x + 18. * u, 0.),
            pos + vec2(0., 28. * u),
        );
        block(&p, r, glass(193));
        p.galley(r.min + vec2(9., 4.) * u, galley, PAPER);
    }
    for (i, (msg, _)) in log
        .chat
        .iter()
        .rev()
        .filter(|(_, at)| now - at < 10. || *page == Page::Chat)
        .enumerate()
    {
        let pos = pos2(24. * u, screen.bottom() - (162. + 27. * i as f32) * u);
        let galley = p.layout_no_wrap(msg.clone(), FontId::proportional(13. * u), PAPER);
        block(
            &p,
            Rect::from_min_size(pos, galley.size() + vec2(16., 8.) * u),
            glass(167),
        );
        p.galley(pos + vec2(8., 4.) * u, galley, PAPER);
    }
    if log.timer > 0. {
        let at = pos2(screen.center().x, screen.bottom() - 116. * u);
        block(
            &p,
            Rect::from_center_size(at, vec2(308., 30.) * u),
            glass(199),
        );
        text(
            &p,
            at,
            Align2::CENTER_CENTER,
            &log.message,
            FontId::proportional(14. * u),
            MINT,
        );
    }
    if *page == Page::Chat {
        Area::new(Id::new("chat"))
            .anchor(Align2::LEFT_BOTTOM, vec2(24., -95.) * u)
            .show(ctx, |ui| {
                let edit = ui.add(
                    TextEdit::singleline(&mut log.input)
                        .hint_text("Сообщение")
                        .desired_width(350.)
                        .char_limit(88),
                );
                edit.request_focus();
                if ui.input(|i| i.key_pressed(Key::Enter)) && !log.input.trim().is_empty() {
                    if let Some(m) = live {
                        m.action(Action::Say(std::mem::take(&mut log.input)))
                    }
                    *page = Page::Play;
                }
            });
    }
    let match_over = status.phase == Phase::Final && live.is_some();
    if board || match_over || *page == Page::Score {
        Window::new("scoreboard")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .auto_sized()
            .show(ctx, |ui| {
                let interactive = *page == Page::Score || match_over;
                if let Some(id) = crate::scoreboard::table(
                    ui,
                    v,
                    interactive && live.is_some(),
                    screen.size(),
                    l.venue,
                ) {
                    log.report = Some((id, frame.players[id as usize].name.clone()));
                }
                // Never keep the report/mute menu open for a new occupant.
                if !interactive
                    || log.report.as_ref().is_some_and(|(id, name)| {
                        let p = &frame.players[*id as usize];
                        p.bot || p.name.is_empty() || *id as usize == v.id || p.name != *name
                    })
                {
                    log.report = None;
                }
                if let Some((id, _)) = log.report {
                    ui.horizontal_wrapped(|ui| {
                        let slot = id as usize;
                        ui.label(&frame.players[slot].name);
                        if slot / 5 == v.id / 5
                            && !solo
                            && let Some(radio) = live.and_then(|m| m.radio.as_ref())
                            && ui
                                .small_button(if radio.output.muted(slot) {
                                    "Включить голос"
                                } else {
                                    "Заглушить"
                                })
                                .clicked()
                        {
                            radio.output.toggle_mute(slot);
                        }
                        ui.weak("Жалоба");
                        for reason in ["Грубость", "Нечестная игра", "Помехи"]
                        {
                            if ui.small_button(reason).clicked() {
                                if let Some(m) = live {
                                    m.action(Action::Report {
                                        target: id,
                                        reason: reason.into(),
                                    })
                                }
                                log.report = None;
                            }
                        }
                        if ui.small_button("Отмена").clicked() {
                            log.report = None;
                        }
                    });
                }
                if interactive {
                    ui.horizontal_wrapped(|ui| {
                        if !solo
                            && status.phase == Phase::Buy
                            && *page == Page::Score
                            && let Some(m) = live
                            && ui.button("Сменить отряд").clicked()
                        {
                            m.action(Action::SwitchTeam);
                            *page = Page::Play;
                        }
                        if match_over {
                            if let Some(m) = live
                                && ui.button("Ещё матч").clicked()
                            {
                                m.action(Action::Rematch);
                                *page = Page::Play
                            }
                            if ui.button("В меню").clicked() {
                                *page = Page::Home
                            }
                        } else if *page == Page::Score && ui.button("Закрыть").clicked() {
                            *page = Page::Play
                        }
                    });
                }
            });
    }
}
pub fn shop(ctx: &Context, view: &View, l: &Level, live: &Live, page: &mut Page) {
    let f = &view.frame;
    let me = &f.players[view.id];
    let open = f.can_shop(view.id, view.rules.mode);
    Window::new("buy")
        .title_bar(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(428.);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("SUPPLY   /   07")
                        .font(title(30.))
                        .color(MINT),
                );
                ui.label(format!("{} ¤", me.credits));
            });
            ui.separator();
            if !open {
                ui.label("Покупки доступны во время подготовки");
            }
            let items = Kind::ALL
                .into_iter()
                .filter(|w| *w != Kind::Blade)
                .map(Purchase::Weapon)
                .chain([Purchase::Plate, Purchase::Tool])
                .filter(|i| *i != Purchase::Tool || view.rules.mode == Mode::Relay);
            for item in items {
                let price = if view.rules.mode == Mode::Relay {
                    item.price(&l.catalog)
                } else {
                    0
                };
                let (name, owned) = match item {
                    Purchase::Weapon(w) => (
                        l.catalog[w].name.as_str(),
                        me.kit.slots[w.slot()].is_some_and(|gun| gun.kind == w),
                    ),
                    Purchase::Plate => ("Броня", me.armor == 100),
                    Purchase::Tool => ("Комплект сапёра", me.tool || f.status.attack == me.side),
                };
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            open && !owned && me.credits >= price,
                            Button::new(format!("{price} ¤")).min_size(vec2(86., 23.)),
                        )
                        .clicked()
                    {
                        live.action(Action::Buy(item))
                    }
                    ui.label(name);
                    if owned {
                        ui.weak("—");
                    }
                });
            }
            if ui.button("Назад    B").clicked() {
                *page = Page::Play
            }
        });
}
use bw_weapons::Kind;
