//! Match shop. Read eligibility from the same rules as the authority. A
//! request only identifies an item. Wait for the host to update equipment.
use crate::{match_ui, ui::*};
use bw_modes::{Mode, Phase};
use bw_session::View;
use bw_shared::{
    Cloud,
    arena::{ABSORB_PERCENT, BLAST_RADIUS, BuyError, Purchase},
};
use bw_weapons::{Catalog, Kind};
use egui::*;
use std::path::Path;
use tide_input::{Input, Key as Physical};

const ITEMS: [Purchase; 9] = [
    Purchase::Weapon(Kind::Rifle),
    Purchase::Weapon(Kind::Marksman),
    Purchase::Weapon(Kind::Smg),
    Purchase::Weapon(Kind::Shotgun),
    Purchase::Weapon(Kind::Pistol),
    Purchase::Plate,
    Purchase::Weapon(Kind::Smoke),
    Purchase::Weapon(Kind::Frag),
    Purchase::Tool,
];
const SIZE: [usize; 2] = [512, 208];
const PANEL: Color32 = Color32::from_rgb(15, 32, 43);
const TILE: Color32 = Color32::from_rgb(23, 44, 56);
const GOLD: Color32 = Color32::from_rgb(255, 202, 123);

fn art(item: Purchase) -> &'static str {
    match item {
        Purchase::Weapon(w) => Catalog::FILES[w.index()],
        Purchase::Plate => "carrier",
        Purchase::Tool => "tester",
    }
}

fn label(c: &Catalog, item: Purchase) -> &str {
    match item {
        Purchase::Weapon(w) => &c[w].name,
        Purchase::Plate => "Бронежилет",
        Purchase::Tool => "Комплект сапёра",
    }
}

fn category(item: Purchase) -> &'static str {
    match item {
        Purchase::Weapon(w) => match w {
            Kind::Rifle => "Штурмовая винтовка",
            Kind::Marksman => "Снайперская винтовка",
            Kind::Smg => "Пистолет-пулемёт",
            Kind::Shotgun => "Дробовик",
            Kind::Pistol => "Пистолет",
            Kind::Blade => "Нож",
            Kind::Smoke => "Дымовая граната",
            Kind::Frag => "Осколочная граната",
        },
        Purchase::Plate => "Защита",
        Purchase::Tool => "Обезвреживание",
    }
}

fn details(item: Purchase, v: &View, c: &Catalog) -> [(&'static str, String); 4] {
    let p = &v.frame.players[v.id];
    match item {
        Purchase::Plate => [
            ("Текущая броня", p.armor.to_string()),
            ("После покупки", "100".into()),
            ("Поглощение урона", format!("{ABSORB_PERCENT}%")),
            ("Защищает", "Тело и голову".into()),
        ],
        Purchase::Tool => [
            ("Режим", "Реле".into()),
            ("Сторона", "Защита".into()),
            (
                "Без комплекта",
                format!("{:.1} с", v.rules.disarm_time(false)),
            ),
            (
                "С комплектом",
                format!("{:.1} с", v.rules.disarm_time(true)),
            ),
        ],
        Purchase::Weapon(Kind::Smoke) => [
            ("Действие", "Завеса".into()),
            ("Время", format!("{:.0} с", Cloud::LIFETIME)),
            ("Радиус до", format!("{:.1} м", Cloud::MAX_RADIUS)),
            ("Количество", c[Kind::Smoke].clip.to_string()),
        ],
        Purchase::Weapon(Kind::Frag) => [
            ("Действие", "Взрыв".into()),
            ("Урон до", c[Kind::Frag].damage.to_string()),
            ("Радиус", format!("{BLAST_RADIUS} м")),
            ("Количество", c[Kind::Frag].clip.to_string()),
        ],
        Purchase::Weapon(w) => {
            let gun = &c[w];
            let damage = if gun.pellets > 1 {
                format!("{} × {}", gun.pellets, gun.damage)
            } else {
                gun.damage.to_string()
            };
            [
                ("Базовый урон", damage),
                ("Магазин / запас", format!("{} / {}", gun.clip, gun.reserve)),
                ("Темп до", format!("{:.0} выстр/мин", 60. / gun.period)),
                ("Перезарядка", format!("{:.2} с", gun.reload_time)),
            ]
        }
    }
}

// Single RGBA atlas for all nine cards, including transparent padding.
// Upload at startup so opening the menu never waits on disk I/O.
fn atlas(root: &Path) -> anyhow::Result<ColorImage> {
    let [w, h] = SIZE;
    let mut bytes = vec![0; w * h * 9 * 4];
    for (index, item) in ITEMS.into_iter().enumerate() {
        let path = root.join("ui/supply").join(format!("{}.png", art(item)));
        let image = tide_assets::surface::rgba(&path, [w as u32, h as u32])?;
        for (y, row) in image.as_raw().chunks_exact(w * 4).enumerate() {
            let start = ((index / 3 * h + y) * 3 + index % 3) * w * 4;
            bytes[start..start + row.len()].copy_from_slice(row);
        }
    }
    Ok(ColorImage::from_rgba_unmultiplied([3 * w, 3 * h], &bytes))
}

fn uv(index: usize) -> Rect {
    Rect::from_min_size(
        pos2((index % 3) as f32, (index / 3) as f32) / 3.,
        Vec2::splat(1. / 3.),
    )
}

pub struct Supply {
    atlas: TextureHandle,
    selected: usize,
    pointer: Option<Pos2>,
}

impl Supply {
    pub fn load(ctx: &Context, root: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            atlas: ctx.load_texture("supply", atlas(root)?, TextureOptions::LINEAR),
            selected: 5,
            pointer: None,
        })
    }

    /// Move the focus without spending credits. Use physical press edges,
    /// including when the OS repeats a held Enter key.
    pub fn keyboard(&mut self, input: &mut Input) -> Option<usize> {
        use Physical::*;
        let keys = [
            Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
        ];
        for (i, key) in keys.into_iter().enumerate() {
            if input.take(key) {
                self.selected = i;
            }
        }
        let dx = input.take(ArrowRight) as usize + 2 * input.take(ArrowLeft) as usize;
        let dy = input.take(ArrowDown) as usize + 2 * input.take(ArrowUp) as usize;
        self.selected = (self.selected / 3 + dy) % 3 * 3 + (self.selected % 3 + dx) % 3;
        (input.take(Enter) || input.take(NumpadEnter)).then_some(self.selected)
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        v: &View,
        c: &Catalog,
        confirm: Option<usize>,
        log: &match_ui::Log,
    ) -> (Option<Purchase>, bool) {
        let mut clicked = confirm;
        let mut close = false;
        let mode = v.rules.mode;
        let me = &v.frame.players[v.id];
        let relay = mode == Mode::Relay;
        let status = &v.frame.status;
        let quote = |item| v.frame.quote(c, v.id, mode, item);
        let screen = ctx.content_rect();
        let k = (screen.width() / 1110.)
            .min(screen.height() / 672.)
            .min(1.6);
        let origin = screen.center() - vec2(520., 306.) * k;
        let pt = |x, y| origin + vec2(x, y) * k;
        let rect = |x, y, w, h| Rect::from_min_size(pt(x, y), vec2(w, h) * k);
        let card = |i: usize| {
            rect(
                20. + (i % 3) as f32 * 218.,
                94. + (i / 3) as f32 * 152.,
                208.,
                142.,
            )
        };
        let font = |s| FontId::proportional(s * k);
        let money = |n| format!("{n} ¤");
        let pointer = ctx.pointer_hover_pos();
        let moved = self.pointer != pointer;
        self.pointer = pointer;
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("supply")));
        let show = |i: usize, center: Pos2, width: f32, tint: Color32| {
            let extent = vec2(width, width * SIZE[1] as f32 / SIZE[0] as f32) * k;
            p.image(
                self.atlas.id(),
                Rect::from_center_size(center, extent),
                uv(i),
                tint,
            );
        };
        let button = rect(704., 477., 300., 47.);
        let back = rect(879., 557., 141., 37.);
        let mut over = false;
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            for (i, item) in ITEMS.into_iter().enumerate() {
                let resp = ui.interact(card(i), Id::new(("offer", i)), Sense::click());
                if (resp.hovered() && moved && confirm.is_none()) || resp.clicked() {
                    self.selected = i;
                }
                if quote(item).is_ok() {
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                    resp.on_hover_cursor(CursorIcon::PointingHand);
                }
            }
            if quote(ITEMS[self.selected]).is_ok() {
                let resp = ui
                    .interact(button, Id::new("acquire"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                over = resp.hovered();
                if resp.clicked() {
                    clicked = Some(self.selected);
                }
            }
            close = ui
                .interact(back, Id::new("leave-supply"), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked();
        });

        p.rect_filled(screen, 0., glass(180));
        block(&p, rect(0., 0., 1040., 612.), glass(249));
        let edge = Color32::from_rgb(54, 78, 90);
        let rule = |x, y, w, tint| {
            p.line_segment([pt(x, y), pt(x + w, y)], Stroke::new(k, tint));
        };
        let side = match_ui::color(me.side);
        logo(&p, pt(22., 24.), 34. * k, MINT);
        text(
            &p,
            pt(69., 39.),
            Align2::LEFT_CENTER,
            "СНАБЖЕНИЕ",
            title(34. * k),
            PAPER,
        );
        let duty = if !relay {
            match_ui::mode_label(mode)
        } else if status.attack == me.side {
            "Атака"
        } else {
            "Защита"
        };
        let team = if mode == Mode::Deathmatch {
            me.name.as_str()
        } else {
            match_ui::side(me.side)
        };
        text(
            &p,
            pt(297., 29.),
            Align2::LEFT_CENTER,
            team,
            title(20. * k),
            side,
        );
        text(&p, pt(297., 51.), Align2::LEFT_CENTER, duty, font(14.), DIM);
        let buying = status.phase == Phase::Buy;
        let time = status.remaining.ceil().max(0.) as u32;
        let caption = if buying {
            "ПОДГОТОВКА"
        } else {
            "ДО КОНЦА ФАЗЫ"
        };
        text(
            &p,
            pt(652., 40.),
            Align2::RIGHT_CENTER,
            caption,
            font(13.),
            DIM,
        );
        let timer_tint = if time <= 5 && buying { ORANGE } else { PAPER };
        text(
            &p,
            pt(687., 39.),
            Align2::LEFT_CENTER,
            format!("{:02}:{:02}", time / 60, time % 60),
            title(30. * k),
            timer_tint,
        );
        text(
            &p,
            pt(1014., 39.),
            Align2::RIGHT_CENTER,
            if relay {
                money(me.credits)
            } else {
                "Без лимита".into()
            },
            title(30. * k),
            MINT,
        );
        rule(20., 76., 1000., edge);
        if buying {
            let progress = (status.remaining / v.rules.buy).clamp(0., 1.);
            block(
                &p,
                rect(20., 75., 1000. * progress, 2.),
                if time <= 5 { ORANGE } else { MINT },
            );
        }

        for (i, item) in ITEMS.into_iter().enumerate() {
            let r = card(i);
            let at = |x, y| r.min + vec2(x, y) * k;
            let active = self.selected == i;
            let decision = quote(item);
            let tint = match decision {
                Ok(_) => MINT,
                Err(BuyError::Owned) => PAPER,
                Err(BuyError::Short(_)) => GOLD,
                Err(_) => DIM,
            };
            let color = if active {
                Color32::from_rgb(25, 69, 77)
            } else if decision.is_ok() {
                TILE
            } else {
                PANEL
            };
            block(&p, r, color);
            if active {
                p.rect_stroke(r, 3., Stroke::new(1.9 * k, MINT), StrokeKind::Inside);
                block(
                    &p,
                    Rect::from_min_size(at(0., 12.), vec2(4., 20.) * k),
                    MINT,
                );
            }
            text(
                &p,
                at(13., 20.),
                Align2::LEFT_CENTER,
                i + 1,
                mono(14. * k),
                if active { MINT } else { DIM },
            );
            let price = match decision {
                Err(BuyError::Owned) => "В наборе".into(),
                Err(BuyError::DefenseOnly) => "Для защиты".into(),
                Err(BuyError::Unavailable) => "Только в Реле".into(),
                _ if !relay => "Бесплатно".into(),
                _ => money(item.price(c)),
            };
            text(
                &p,
                at(195., 20.),
                Align2::RIGHT_CENTER,
                price,
                font(14.),
                tint,
            );
            let opacity = if active || decision.is_ok() { 255 } else { 175 };
            show(i, at(104., 71.), 166., Color32::from_white_alpha(opacity));
            let tint = if !active && decision.is_err() {
                DIM
            } else {
                PAPER
            };
            text(
                &p,
                at(104., 120.),
                Align2::CENTER_CENTER,
                label(c, item),
                font(16.),
                tint,
            );
        }

        let index = self.selected;
        let item = ITEMS[index];
        let state = quote(item);
        block(&p, rect(688., 94., 332., 446.), PANEL);
        let left = |y| pt(706., y);
        let right = |y| pt(1002., y);
        text(
            &p,
            left(127.),
            Align2::LEFT_CENTER,
            label(c, item),
            title(29. * k),
            PAPER,
        );
        text(
            &p,
            left(154.),
            Align2::LEFT_CENTER,
            category(item),
            font(14.),
            MINT,
        );
        show(index, pt(854., 228.), 264., Color32::WHITE);
        rule(706., 295., 296., edge);
        for (row, (key, value)) in details(item, v, c).into_iter().enumerate() {
            let y = 316. + row as f32 * 27.;
            text(&p, left(y), Align2::LEFT_CENTER, key, font(14.), DIM);
            text(&p, right(y), Align2::RIGHT_CENTER, value, font(15.), PAPER);
        }
        rule(706., 420., 296., edge);
        let info = if !me.alive() {
            "Ожидайте возрождения".into()
        } else if let Purchase::Weapon(w) = item
            && let Some(old) = me.kit.slots[w.slot()]
            && old.kind != w
        {
            format!("Заменит {}", c[old.kind].name)
        } else if let Ok(n) = state
            && relay
        {
            format!("Останется {}", money(me.credits - n))
        } else if !relay {
            "Свободный выбор снаряжения".into()
        } else {
            format!("Стоимость {}", money(item.price(c)))
        };
        text(&p, left(447.), Align2::LEFT_CENTER, info, font(14.), DIM);
        let (action, bg, fg) = match state {
            Ok(price) => {
                let name = if relay {
                    format!("Купить   ·   {}", money(price))
                } else {
                    "Взять".into()
                };
                (name, if over { PAPER } else { MINT }, INK)
            }
            Err(BuyError::Short(n)) => (format!("Не хватает {}", money(n)), TILE, GOLD),
            Err(BuyError::Owned) => ("Уже в наборе".into(), TILE, MINT),
            Err(BuyError::DefenseOnly) => ("Только для защиты".into(), TILE, DIM),
            Err(BuyError::Unavailable) => ("Только в режиме «Реле»".into(), TILE, DIM),
            Err(BuyError::Closed) => ("Снабжение закрыто".into(), TILE, DIM),
        };
        block(&p, button, bg);
        text(
            &p,
            button.center(),
            Align2::CENTER_CENTER,
            action,
            font(16.),
            fg,
        );
        text(
            &p,
            pt(22., 575.),
            Align2::LEFT_CENTER,
            "1–9 или стрелки   ·   выбор       Enter или щелчок   ·   взять",
            font(14.),
            DIM,
        );
        if log.timer > 0. {
            place_name(&p, rect(509., 557., 349., 37.), &log.message, 14. * k, MINT);
        }
        block(&p, back, TILE);
        text(
            &p,
            back.center(),
            Align2::CENTER_CENTER,
            "B    Закрыть",
            font(15.),
            PAPER,
        );
        let request = clicked
            .map(|i| ITEMS[i])
            .filter(|item| quote(*item).is_ok() && !close);
        (request, close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_offer_has_unique_artwork_and_correct_padding() {
        let sheet = atlas(Path::new("../../assets")).unwrap();
        let [w, h] = SIZE;
        assert_eq!(sheet.size, [w * 3, h * 3]);
        for (index, item) in ITEMS.into_iter().enumerate() {
            assert!(!ITEMS[..index].contains(&item));
            let mut covered = 0;
            for y in 0..h {
                for x in 0..w {
                    let pixel = sheet[(x + index % 3 * w, y + index / 3 * h)];
                    if pixel.a() > 16 {
                        covered += 1;
                        assert!(x >= 2 && y >= 2 && x < w - 2 && y < h - 2);
                    }
                }
            }
            assert!(covered > 1500, "{item:?}");
        }
    }

    #[test]
    fn selection_wraps_and_confirmation_uses_a_press_edge() {
        let mut input = Input::default();
        let mut supply = Supply::load(&Context::default(), Path::new("../../assets")).unwrap();
        let key = |k| tide_input::Button::Key(k);
        input.change(key(Physical::Digit1), true);
        assert_eq!(supply.keyboard(&mut input), None);
        assert_eq!(supply.selected, 0);
        input.change(key(Physical::ArrowLeft), true);
        input.change(key(Physical::ArrowUp), true);
        input.change(key(Physical::Enter), true);
        assert_eq!(supply.keyboard(&mut input), Some(8));
        input.change(key(Physical::Enter), true);
        assert_eq!(supply.keyboard(&mut input), None);
        input.change(key(Physical::ArrowRight), true);
        input.change(key(Physical::ArrowDown), true);
        assert_eq!(supply.keyboard(&mut input), None);
        assert_eq!(supply.selected, 0);
    }
}
