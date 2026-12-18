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
    pub report: Option<u8>,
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
    profile: bool,
    live: Option<&Live>,
    page: &mut Page,
) {
    let frame = &v.frame;
    let status = &frame.status;
    let me = &frame.players[v.id];
    let solo = v.rules.mode == Mode::Deathmatch;
    let screen = ctx.content_rect();
    let u = (screen.height() / 800.).clamp(0.72, 1.75);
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
    if profile {
        let s = &v.stats;
        let net = if live.is_some_and(|s| matches!(s.kind, bw_session::MatchKind::Remote(_))) {
            format!(
                "RTT {:.1} ms   JIT {:.1}\nLOSS {:.1}%  TICK {:.2} ms",
                s.ping_ms,
                s.jitter_ms,
                s.loss * 100.,
                s.tick_ms
            )
        } else {
            format!("{} Hz   {:.2} ms", v.rules.hz, s.tick_ms)
        };
        let r = Rect::from_min_size(
            pos2(screen.right() - 244. * u, 253. * u),
            vec2(220., 48.) * u,
        );
        block(&p, r, glass(217));
        text(
            &p,
            r.center(),
            Align2::CENTER_CENTER,
            net,
            mono(12.5 * u),
            MINT,
        )
    }
    if status.actor == Some(me.id) {
        let bar = Rect::from_center_size(screen.center() + vec2(0., 70.) * u, vec2(208., 10.) * u);
        block(&p, bar, glass(200));
        block(
            &p,
            Rect::from_min_size(bar.min, vec2(bar.width() * status.progress, bar.height())),
            MINT,
        )
    }
    if frame.can_interact(l, v.id) && v.rules.mode == Mode::Relay {
        let r = Rect::from_center_size(screen.center() + vec2(0., 102.) * u, vec2(260., 32.) * u);
        block(&p, r, glass(211));
        text(
            &p,
            r.center(),
            Align2::CENTER_CENTER,
            if status.phase == Phase::Armed {
                "Удерживай E  ·  Обезвредить"
            } else {
                "Удерживай E  ·  Установить"
            },
            FontId::proportional(15. * u),
            PAPER,
        );
    }
    if !me.alive() {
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
        let pos = pos2(
            screen.right() - 24. * u,
            (if profile { 323. } else { 66. } + 33. * i as f32) * u,
        );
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
    if board || status.phase == Phase::Final || *page == Page::Score {
        Window::new("scoreboard")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .max_height(screen.height() - 32.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.set_min_width((screen.width() - 56.).min(575.));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if status.phase == Phase::Final {
                            "MATCH   /   FINAL"
                        } else {
                            "CALDERA   /   07"
                        })
                        .font(title(29.))
                        .color(MINT),
                    );
                    ui.label(mode_label(v.rules.mode));
                });
                for t in 0..if solo { 1 } else { 2 } {
                    ui.separator();
                    ui.label(
                        RichText::new(if solo {
                            format!("РЕЙТИНГ   /   ДО {}", v.rules.limit)
                        } else {
                            format!("{}   /   {}", side(t), status.score[t as usize])
                        })
                        .font(title(20.))
                        .color(color(t)),
                    );
                    Grid::new(("score", t))
                        .striped(true)
                        .min_col_width(48.)
                        .show(ui, |ui| {
                            for label in [
                                "Игрок",
                                "ОЗ",
                                "Устр.",
                                "Смерти",
                                "Очки",
                                if solo { "Место" } else { "Кредиты" },
                            ] {
                                ui.weak(label);
                            }
                            ui.end_row();
                            let mut players: Vec<_> = frame
                                .players
                                .iter()
                                .filter(|p| !p.name.is_empty() && (solo || p.side == t))
                                .collect();
                            players.sort_by_key(|p| std::cmp::Reverse(p.kills));
                            for player in players {
                                let name = format!(
                                    "{} {}",
                                    if player.bot { "·" } else { "" },
                                    player.name
                                );
                                ui.colored_label(
                                    if player.id == me.id { MINT } else { PAPER },
                                    name,
                                );
                                ui.label(if !player.alive() {
                                    "×".into()
                                } else if frame.allied(v.rules.mode, v.id, player.id as usize) {
                                    player.hp.to_string()
                                } else {
                                    "—".into()
                                });
                                ui.label(player.kills.to_string());
                                ui.label(player.deaths.to_string());
                                ui.label(player.points.to_string());
                                ui.label(if solo {
                                    format!(
                                        "#{}",
                                        1 + frame
                                            .players
                                            .iter()
                                            .filter(|p| p.kills > player.kills)
                                            .count()
                                    )
                                } else if player.side == me.side {
                                    player.credits.to_string()
                                } else {
                                    "—".into()
                                });
                                if !player.bot
                                    && player.id != me.id
                                    && live.is_some()
                                    && ui.small_button("Жалоба").clicked()
                                {
                                    log.report = Some(player.id)
                                }
                                ui.end_row()
                            }
                        });
                }
                if let Some(id) = log.report {
                    ui.horizontal(|ui| {
                        ui.label("Причина");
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
                    });
                }
                if !solo
                    && status.phase == Phase::Buy
                    && *page == Page::Score
                    && let Some(m) = live
                    && ui.button("Сменить отряд").clicked()
                {
                    m.action(Action::SwitchTeam);
                    *page = Page::Play;
                }
                if status.phase == Phase::Final {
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
