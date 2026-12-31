//! Compact match table shared by the held overlay, roster menu and spectator.
use crate::match_ui::{color, mode_label, side};
use bw_modes::{Mode, Phase};
use bw_session::View;
use bw_shared::{Player, Venue};
use egui::*;
use std::cmp::Reverse;
use tide_ui::*;

const COLUMNS: [f32; 6] = [0.39, 0.493, 0.598, 0.706, 0.811, 0.931];

fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}
fn field(rect: Rect, column: usize) -> Pos2 {
    pos2(
        rect.left() + rect.width() * COLUMNS[column],
        rect.center().y,
    )
}
fn line(p: &Painter, r: Rect, height: f32, c: Color32) {
    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), height)), 0., c);
}
fn banner(ui: &mut Ui, v: &View, u: f32, venue: Venue) {
    let r = row(ui, 50. * u);
    let p = ui.painter();
    let mid = r.center().y;
    let final_score = v.frame.status.phase == Phase::Final;
    logo(p, r.left_center() + vec2(9., -12.) * u, 29. * u, MINT);
    text(
        p,
        pos2(r.left() + 52. * u, mid),
        Align2::LEFT_CENTER,
        if final_score {
            "ИТОГИ МАТЧА"
        } else {
            match venue {
                Venue::Caldera => "CALDERA  /  07",
                Venue::Fjell => "FJELL  /  12",
            }
        },
        title(27. * u),
        PAPER,
    );
    let right = r.right() - 12. * u;
    text(
        p,
        pos2(right, mid),
        Align2::RIGHT_CENTER,
        mode_label(v.rules.mode),
        FontId::proportional(14. * u),
        DIM,
    );
}
fn team(ui: &mut Ui, v: &View, t: u8, count: u8, alive: u8, u: f32) {
    let status = &v.frame.status;
    let solo = v.rules.mode == Mode::Deathmatch;
    let tint = color(t);
    let r = row(ui, 34. * u);
    let p = ui.painter();
    p.rect_filled(r, 1., tint.gamma_multiply(0.11));
    line(p, r, 1., tint.gamma_multiply(0.65));
    let info = if solo {
        format!("ДО {} УСТРАНЕНИЙ", v.rules.limit)
    } else if v.rules.mode == Mode::TeamDeathmatch {
        format!("ДО {} ОЧКОВ", v.rules.limit)
    } else if status.attack == t {
        "АТАКА".into()
    } else {
        "ЗАЩИТА".into()
    };
    let mid = r.center().y;
    let label = if solo {
        "РЕЙТИНГ".into()
    } else {
        format!("{:02}    {}", status.score[t as usize], side(t))
    };
    text(
        p,
        r.left_center() + vec2(12. * u, 0.),
        Align2::LEFT_CENTER,
        label,
        title(22. * u),
        tint,
    );
    text(
        p,
        pos2(r.left() + r.width() * 0.37, mid),
        Align2::LEFT_CENTER,
        info,
        FontId::proportional(12. * u),
        PAPER,
    );
    text(
        p,
        r.right_center() - vec2(14. * u, 0.),
        Align2::RIGHT_CENTER,
        format!("В СТРОЮ    {alive} / {count}"),
        FontId::proportional(12. * u),
        tint,
    );

    let r = row(ui, 24. * u);
    let p = ui.painter();
    let small = FontId::proportional(11.5 * u);
    text(
        p,
        r.left_center() + vec2(12. * u, 0.),
        Align2::LEFT_CENTER,
        "ИГРОК",
        small.clone(),
        DIM,
    );
    for (i, label) in [
        "ОЗ",
        "БРОНЯ",
        "УСТР.",
        "СМЕРТИ",
        "ОЧКИ",
        if solo { "МЕСТО" } else { "КРЕДИТЫ" },
    ]
    .iter()
    .enumerate()
    {
        text(
            p,
            field(r, i),
            Align2::CENTER_CENTER,
            label,
            small.clone(),
            DIM,
        );
    }
}

fn entries(v: &View, player: &Player, solo: bool) -> [String; 6] {
    let ally = v.frame.allied(v.rules.mode, v.id, player.id as usize);
    let visible = |n: u8| {
        if !player.alive() {
            "×".into()
        } else if ally {
            n.to_string()
        } else {
            "—".into()
        }
    };
    [
        visible(player.hp),
        visible(player.armor),
        player.kills.to_string(),
        player.deaths.to_string(),
        player.points.to_string(),
        if solo {
            format!(
                "#{}",
                1 + v
                    .frame
                    .players
                    .iter()
                    .filter(|p| !p.name.is_empty() && p.kills > player.kills)
                    .count()
            )
        } else if ally {
            player.credits.to_string()
        } else {
            "—".into()
        },
    ]
}

fn person(ui: &mut Ui, v: &View, player: &Player, index: usize, selectable: bool, u: f32) -> bool {
    let solo = v.rules.mode == Mode::Deathmatch;
    let own = player.id as usize == v.id;
    let tint = color(if solo { 0 } else { player.side });
    let r = row(ui, 30. * u);
    let (hot, clicked) = if selectable && !own && !player.bot {
        let resp = ui
            .interact(r, ui.id().with(("pilot", player.id)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Выбрать игрока");
        (resp.hovered(), resp.clicked())
    } else {
        (false, false)
    };
    let p = ui.painter();
    let base = if own {
        tint.gamma_multiply(0.15)
    } else if hot {
        Color32::from_rgb(35, 68, 77)
    } else if index.is_multiple_of(2) {
        Color32::from_rgb(20, 41, 51)
    } else {
        Color32::from_rgb(16, 35, 44)
    };
    p.rect_filled(r, 1., base);
    if own {
        p.rect_filled(
            Rect::from_min_size(r.min, vec2(3. * u, r.height())),
            0.,
            tint,
        );
    }
    let ink = if own {
        tint
    } else if !player.alive() {
        DIM
    } else {
        PAPER
    };
    let at = r.left_center() + vec2(12. * u, 0.);
    let badge = if own {
        "ВЫ"
    } else if player.bot {
        "ИИ"
    } else {
        "•"
    };
    text(
        p,
        at,
        Align2::LEFT_CENTER,
        badge,
        FontId::proportional(10.5 * u),
        if own { tint } else { DIM },
    );
    let name = at + vec2(24. * u, 0.);
    let limit = pos2(r.left() + r.width() * 0.335, r.bottom());
    let name_area = p.with_clip_rect(Rect::from_min_max(pos2(name.x, r.top()), limit));
    text(
        &name_area,
        name,
        Align2::LEFT_CENTER,
        &player.name,
        FontId::proportional(14.5 * u),
        ink,
    );
    let score = entries(v, player, solo);
    for (i, entry) in score.iter().enumerate() {
        let col = if i == 0 && player.hp < 30 && player.alive() && entry != "—" {
            ORANGE
        } else if entry == "—" || entry == "×" {
            DIM
        } else if own || (solo && i == 5 && entry == "#1") {
            tint
        } else {
            ink
        };
        text(
            p,
            field(r, i),
            Align2::CENTER_CENTER,
            entry,
            if i == 2 || i == 4 {
                title(19. * u)
            } else {
                mono(14. * u)
            },
            col,
        );
    }
    clicked
}

pub fn table(ui: &mut Ui, v: &View, selectable: bool, room: Vec2, venue: Venue) -> Option<u8> {
    let solo = v.rules.mode == Mode::Deathmatch;
    let width = (room.x - 66.).clamp(355., 792.);
    let u = ((room.y - if selectable { 153. } else { 128. }) / if solo { 418. } else { 486. })
        .min(width / 580.)
        .clamp(0.65, 1.12);
    ui.set_width(width);
    let mut selected = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        banner(ui, v, u, venue);
        let mut order: [usize; 10] = std::array::from_fn(|i| i);
        order.sort_unstable_by_key(|&i| {
            let p = &v.frame.players[i];
            (Reverse(p.kills), Reverse(p.points), p.deaths, p.id)
        });
        for t in 0..if solo { 1 } else { 2 } {
            if t > 0 {
                ui.add_space(10. * u);
            }
            let roster = order
                .iter()
                .map(|&i| &v.frame.players[i])
                .filter(|p| !p.name.is_empty() && (solo || p.side == t));
            team(
                ui,
                v,
                t,
                roster.clone().count() as u8,
                roster.clone().filter(|p| p.alive()).count() as u8,
                u,
            );
            for (i, player) in roster.enumerate() {
                if person(ui, v, player, i, selectable, u) {
                    selected = Some(player.id);
                }
            }
        }
    });
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Page,
        match_ui::{Log, overlay},
    };
    use bw_modes::Rules;
    use bw_shared::{Level, arena::Arena};
    use std::{path::Path, time::Instant};
    #[test]
    fn ten_names_survive_resize_in_all_score_tables() {
        let root = Path::new("../../assets");
        let level = Level::load(root).unwrap();
        let ctx = Context::default();
        configure(&ctx, root).unwrap();
        for mode in [Mode::Relay, Mode::Deathmatch, Mode::TeamDeathmatch] {
            let rules = Rules {
                mode,
                ..Default::default()
            };
            let mut frame = Arena::new(&level, rules).frame;
            for p in &mut frame.players {
                p.name = format!("Roster{}", p.id);
            }
            let view = View {
                id: 0,
                frame,
                visible: [true; 10],
                rules,
                stats: Default::default(),
                waiting_for: 0,
                marks: Default::default(),
                instant: Instant::now(),
            };
            for (width, height) in [
                (1280f32, 720f32),
                (640., 360.),
                (1024., 576.),
                (800., 600.),
                (1920., 1080.),
            ] {
                let scale = (width / 1030.).min(height / 645.).clamp(0.5, 1.55);
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height) / scale);
                let mut rendered = [false; 10];
                for _ in 0..4 {
                    let result = ctx.run(
                        RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ctx| {
                            overlay(
                                ctx,
                                &view,
                                &level,
                                &mut Log::default(),
                                1.,
                                true,
                                &crate::Prefs::default(),
                                None,
                                &mut Page::Play,
                            )
                        },
                    );
                    rendered.fill(false);
                    for clipped in result.shapes {
                        if let Shape::Text(t) = clipped.shape
                            && let Some(num) = t.galley.text().strip_prefix("Roster")
                        {
                            let id = num.parse::<usize>().unwrap();
                            let rect = Rect::from_min_size(t.pos, t.galley.size());
                            rendered[id] = screen
                                .intersect(clipped.clip_rect)
                                .expand(1.)
                                .contains_rect(rect);
                        }
                    }
                }
                assert!(
                    rendered.iter().all(|x| *x),
                    "{mode:?} {width}×{height} {rendered:?}"
                );
            }
        }
    }
}
