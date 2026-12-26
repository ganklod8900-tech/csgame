//! Slipway owns a temporary collision world. Restore the selected arena before opening
//! another screen that can start a match, join a server or play a replay.
use crate::{front::action, performance::scale, ui::*};
use anyhow::{Context as _, Result, ensure};
use bw_shared::{
    Command, Level, Range,
    practice::{self, Course, GUNS, ROUNDS, Score, Stage, Trial, Verdict},
};
use bw_weapons::Kind;
use egui::*;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tide_physics::World;

const PATH: &str = "user/slipway.json";
fn name(course: Course) -> &'static str {
    match course {
        Course::Snap => "Реакция",
        Course::Sweep => "Сопровождение",
        Course::Signal => "Сигнал",
    }
}

fn guide(course: Course) -> &'static str {
    match course {
        Course::Snap => "Достаточно одного попадания. На каждую цель даётся две секунды.",
        Course::Sweep => "Сопровождайте каретку. Снимите 100 очков прочности за три секунды.",
        Course::Signal => {
            "Стреляйте по оранжевой мишени с кругом. Пропускайте бирюзовый щит с крестом."
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Book {
    // Indexed by course and weapon in the order of Course::ALL and GUNS.
    best: [[u32; 4]; 3],
}
impl Book {
    fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(data) => {
                let book: Self = serde_json::from_slice(&data)?;
                ensure!(
                    book.best
                        .iter()
                        .flatten()
                        .all(|&v| v <= ROUNDS as u32 * 200),
                    "Unexpected score"
                );
                Ok(book)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    fn best(&self, course: Course, gun: Kind) -> u32 {
        GUNS.iter()
            .position(|&k| k == gun)
            .map_or(0, |i| self.best[course as usize][i])
    }
    fn submit(&mut self, path: &Path, course: Course, gun: Kind, score: Score) -> Result<bool> {
        ensure!(
            score.resolved() == ROUNDS as u32 && score.points <= 200 * ROUNDS as u32,
            "Invalid trial score"
        );
        let i = GUNS
            .iter()
            .position(|&k| k == gun)
            .context("Not a trial weapon")?;
        if score.cleared == 0 || score.points <= self.best(course, gun) {
            return Ok(false);
        }
        // Refresh other slots on disk and preserve an unreadable score file.
        let mut latest = Self::load(path)?;
        let win = score.points > latest.best(course, gun);
        if win {
            latest.best[course as usize][i] = score.points;
            tide_core::atomic_save(path, &latest)?;
        }
        *self = latest;
        Ok(win)
    }
}

pub struct Selection {
    pub course: Course,
    pub gun: Kind,
    book: Book,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            course: Course::Snap,
            gun: Kind::Rifle,
            book: Book::load(Path::new(PATH)).unwrap_or_else(|e| {
                tracing::warn!("scores: {e:#}");
                Book::default()
            }),
        }
    }
}
impl Selection {
    pub fn panel(&mut self, ui: &mut Ui, level: &Level) -> bool {
        ui.label(
            RichText::new("15 ПОКАЗОВ   /   5 ДОРОЖЕК")
                .font(mono(12.))
                .color(MINT),
        );
        ui.add_space(8.);
        for course in Course::ALL {
            let main = course == self.course;
            let best = self.book.best(course, self.gun);
            let tag = if best == 0 {
                String::from("—")
            } else {
                format!("{best} очк.")
            };
            if action(ui, name(course), &tag, main) {
                self.course = course;
            }
        }
        ui.add_space(6.);
        ui.label(RichText::new(guide(self.course)).size(15.).color(PAPER));
        ui.add_space(9.);
        ui.label(RichText::new("ОРУЖИЕ").color(DIM).size(12.));
        ui.horizontal_wrapped(|ui| {
            for k in GUNS {
                ui.selectable_value(&mut self.gun, k, &level.catalog[k].name);
            }
        });
        ui.add_space(8.);
        ui.label(RichText::new("Рекорды сохраняются для каждого оружия отдельно. Во время серии позиция фиксирована.").size(13.).color(DIM));
        ui.add_space(8.);
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::click());
        let fill = if response.hovered() { PAPER } else { MINT };
        ui.painter().rect_filled(r, 2., fill);
        text(
            ui.painter(),
            r.center(),
            Align2::CENTER_CENTER,
            "Начать серию",
            FontId::proportional(17.),
            INK,
        );
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}

pub struct Session {
    pub normal: World,
    pub trial: Trial,
    best: u32,
    record: bool,
    unsaved: bool,
    results: [Option<Verdict>; ROUNDS],
}

fn seed() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos()
}
impl Session {
    pub fn enter(l: &mut Level, range: &mut Range, selection: &Selection) -> Result<Self> {
        let world = practice::load_world(&tide_core::asset_dir())?;
        let normal = std::mem::replace(&mut l.world, world);
        let course = selection.course;
        let gun = selection.gun;
        let trial = match Trial::new(l, range, course, gun, seed()) {
            Ok(t) => t,
            Err(e) => {
                l.world = normal;
                return Err(e);
            }
        };
        tracing::info!(?course, ?gun, "started Slipway");
        Ok(Self {
            normal,
            trial,
            best: selection.book.best(course, gun),
            record: false,
            unsaved: false,
            results: [None; ROUNDS],
        })
    }
    pub fn retry(&mut self, l: &Level, range: &mut Range) -> Result<()> {
        self.trial = Trial::new(l, range, self.trial.course, self.trial.weapon, seed())?;
        self.results.fill(None);
        self.record = false;
        self.unsaved = false;
        tracing::info!("restarted Slipway");
        Ok(())
    }
    pub fn advance(
        &mut self,
        l: &Level,
        range: &mut Range,
        cmd: Command,
        selection: &mut Selection,
        trace: bool,
    ) -> bool {
        let t = &mut self.trial;
        let previous = t.stage;
        t.step(l, range, cmd);
        if previous == t.stage {
            return false;
        }
        if trace {
            tracing::info!(stage=?t.stage, cue=t.ordinal(), lane=t.rail()+1, verdict=?t.last,
                shots=t.score.shots, points=t.score.points, "Slipway");
        }
        if t.stage == Stage::Drop {
            self.results[t.ordinal() - 1] = t.last;
        }
        if t.stage != Stage::Done {
            return false;
        }
        match selection
            .book
            .submit(Path::new(PATH), t.course, t.weapon, t.score)
        {
            Ok(record) => {
                self.record = record;
                self.best = selection.book.best(t.course, t.weapon);
            }
            Err(e) => {
                self.unsaved = true;
                tracing::warn!("Saving local score: {e:#}");
            }
        }
        tracing::info!(
            points = t.score.points,
            best = self.best,
            "Slipway complete"
        );
        true
    }

    fn steps(&self, p: &Painter, rect: Rect) {
        let width = rect.width() / ROUNDS as f32;
        for (i, v) in self.results.iter().enumerate() {
            let color = match v {
                Some(Verdict::Head) => PAPER,
                Some(Verdict::Held | Verdict::Hit) => MINT,
                Some(Verdict::Timeout | Verdict::Mistake) => ORANGE,
                None if self.trial.ordinal() == i + 1 => Color32::from_rgb(250, 188, 68),
                None => Color32::from_rgb(62, 86, 98),
            };
            let origin = rect.min + vec2(i as f32 * width, 0.);
            p.rect_filled(
                Rect::from_min_size(origin, vec2(width - 2., rect.height())),
                1.,
                color,
            );
        }
    }

    pub fn overlay(&self, ctx: &Context) {
        let t = &self.trial;
        if t.stage == Stage::Done {
            return;
        }
        let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("match")));
        let screen = ctx.content_rect();
        let u = scale(screen);
        let c = screen.center();
        let header = Rect::from_center_size(pos2(c.x, 57. * u), vec2(349., 66.) * u);
        block(&p, header, glass(224));
        let a = header.min;
        logo(&p, a + vec2(13., 11.) * u, 22. * u, MINT);
        text(
            &p,
            a + vec2(44., 22.) * u,
            Align2::LEFT_CENTER,
            "SLIPWAY  /  08",
            title(19. * u),
            PAPER,
        );
        text(
            &p,
            header.right_top() + vec2(-16., 23.) * u,
            Align2::RIGHT_CENTER,
            format!("{:02}   /   {ROUNDS}", t.ordinal()),
            mono(17. * u),
            MINT,
        );
        self.steps(
            &p,
            Rect::from_min_size(a + vec2(15., 45.) * u, vec2(321., 7.) * u),
        );
        let left = Rect::from_min_size(pos2(24., 24.) * u, vec2(164., 132.) * u);
        block(&p, left, glass(211));
        text(
            &p,
            left.min + vec2(15., 21.) * u,
            Align2::LEFT_CENTER,
            name(t.course),
            FontId::proportional(15. * u),
            PAPER,
        );
        text(
            &p,
            left.min + vec2(14., 58.) * u,
            Align2::LEFT_CENTER,
            format!("{:04}", t.score.points),
            title(44. * u),
            MINT,
        );
        for (n, label, value) in [
            (0, "Серия", t.score.streak.to_string()),
            (1, "Точность", accuracy(t.score)),
        ] {
            let y = (92. + 22. * n as f32) * u;
            text(
                &p,
                left.min + vec2(15. * u, y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(13. * u),
                DIM,
            );
            text(
                &p,
                left.right_top() + vec2(-13. * u, y),
                Align2::RIGHT_CENTER,
                value,
                mono(13. * u),
                PAPER,
            );
        }
        let (label, color) = match t.stage {
            Stage::Wait => (
                format!("Старт через  {}", t.remaining().ceil() as u32),
                PAPER,
            ),
            Stage::Lift => return,
            Stage::Open => {
                let hold = t.protected();
                (
                    if hold {
                        format!("Пропустите   {:.2}", t.remaining())
                    } else {
                        format!("Цель  {:02}    {:.2}", t.rail() + 1, t.remaining())
                    },
                    if hold { MINT } else { PAPER },
                )
            }
            Stage::Drop => match t.last {
                Some(Verdict::Hit) => ("Попадание".into(), MINT),
                Some(Verdict::Head) => ("В голову".into(), MINT),
                Some(Verdict::Mistake) => ("Лишний выстрел".into(), ORANGE),
                Some(Verdict::Timeout) => ("Время вышло".into(), ORANGE),
                Some(Verdict::Held) => ("Верно".into(), MINT),
                None => return,
            },
            Stage::Done => return,
        };
        let banner = Rect::from_center_size(pos2(c.x, 113. * u), vec2(220., 33.) * u);
        block(&p, banner, glass(201));
        text(
            &p,
            banner.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(15. * u),
            color,
        );
        if t.stage == Stage::Wait {
            let r =
                Rect::from_center_size(pos2(c.x, screen.bottom() - 144. * u), vec2(534., 78.) * u);
            block(&p, r, glass(228));
            text(
                &p,
                r.center() - vec2(0., 13.) * u,
                Align2::CENTER_CENTER,
                name(t.course),
                FontId::proportional(18. * u),
                MINT,
            );
            text(
                &p,
                r.center() + vec2(0., 13.) * u,
                Align2::CENTER_CENTER,
                guide(t.course),
                FontId::proportional(12. * u),
                PAPER,
            );
        }
    }
    pub fn result(&self, ctx: &Context, level: &Level) -> Option<ResultAction> {
        let t = &self.trial;
        let score = t.score;
        let mut action = None;
        let p = ctx.layer_painter(LayerId::new(Order::Middle, Id::new("trial_score")));
        p.rect_filled(ctx.content_rect(), 0., glass(169));
        Window::new("slipway_result")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                Frame::new().inner_margin(21).show(ui, |ui| {
                    ui.set_min_width(432.);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("SLIPWAY  08").font(title(29.)).color(PAPER));
                        ui.label(
                            RichText::new(format!(
                                "  /  {}    ·    {}",
                                name(t.course),
                                level.catalog[t.weapon].name
                            ))
                            .size(17.)
                            .color(MINT),
                        );
                    });
                    ui.add_space(8.);
                    let (bar, _) = ui.allocate_exact_size(vec2(432., 7.), Sense::hover());
                    self.steps(ui.painter(), bar);
                    ui.add_space(9.);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(score.points.to_string())
                                .font(title(60.))
                                .color(MINT),
                        );
                        ui.label(RichText::new("очков").color(PAPER).size(17.));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let value = if self.record {
                                "Личный рекорд".into()
                            } else if self.unsaved {
                                "Не удалось сохранить".into()
                            } else if self.best > 0 {
                                format!("Рекорд   {}", self.best)
                            } else {
                                "Первая серия".into()
                            };
                            ui.label(RichText::new(value).size(15.).color(if self.record {
                                MINT
                            } else {
                                DIM
                            }));
                        });
                    });
                    ui.separator();
                    let average = score
                        .mean_ms()
                        .map_or_else(|| "—".into(), |v| format!("{v} мс"));
                    let rows = [
                        (
                            "Поражено",
                            format!(
                                "{} из {}",
                                score.cleared,
                                ROUNDS as u32 - score.held - score.errors
                            ),
                        ),
                        ("Точность", accuracy(score)),
                        (
                            "Попадания / выстрелы",
                            format!("{} / {}", score.hits, score.shots),
                        ),
                        ("В голову", score.heads.to_string()),
                        ("Среднее время до поражения", average),
                        ("Лучшая серия", score.longest.to_string()),
                        ("Пропущено по времени", score.expired.to_string()),
                        (
                            "Щиты без выстрела / ошибки",
                            format!("{} / {}", score.held, score.errors),
                        ),
                    ];
                    for (i, (label, v)) in rows.into_iter().enumerate() {
                        if i == 7 && t.course != Course::Signal {
                            break;
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(432., 19.), Sense::hover());
                        text(
                            ui.painter(),
                            r.left_center(),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(15.),
                            DIM,
                        );
                        text(
                            ui.painter(),
                            r.right_center(),
                            Align2::RIGHT_CENTER,
                            v,
                            mono(15.),
                            PAPER,
                        );
                    }
                    ui.add_space(15.);
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized(
                                [209., 42.],
                                Button::new(RichText::new("Ещё раз    Enter").color(INK))
                                    .fill(MINT),
                            )
                            .clicked()
                        {
                            action = Some(ResultAction::Retry)
                        }
                        if ui
                            .add_sized([209., 42.], Button::new("Упражнения    Esc"))
                            .clicked()
                        {
                            action = Some(ResultAction::Back)
                        }
                    });
                });
            });
        action
    }
}
pub enum ResultAction {
    Retry,
    Back,
}

fn accuracy(score: Score) -> String {
    score
        .accuracy()
        .map_or_else(|| "—".into(), |n| format!("{n}%"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Prefs,
        front::{Choice, Front, Tab},
    };
    use std::{fs, path::Path};

    #[test]
    fn personal_bests_are_partitioned_and_bad_files_are_preserved() {
        let dir =
            std::env::temp_dir().join(format!("slipway-scores-{}-{}", std::process::id(), seed()));
        let path = dir.join("scores.json");
        let mut book = Book::load(&path).unwrap();
        let score = Score {
            points: 1367,
            cleared: 15,
            ..Default::default()
        };
        assert!(
            book.submit(&path, Course::Snap, Kind::Rifle, score)
                .unwrap()
        );
        let mut copy = Book::load(&path).unwrap();
        assert_eq!(copy.best(Course::Snap, Kind::Rifle), 1367);
        assert_eq!(copy.best(Course::Sweep, Kind::Rifle), 0);
        assert_eq!(copy.best(Course::Snap, Kind::Pistol), 0);
        assert!(
            !copy
                .submit(
                    &path,
                    Course::Snap,
                    Kind::Rifle,
                    Score {
                        points: 1330,
                        ..score
                    }
                )
                .unwrap()
        );
        assert!(
            copy.submit(&path, Course::Sweep, Kind::Pistol, score)
                .unwrap()
        );
        assert!(
            book.submit(
                &path,
                Course::Signal,
                Kind::Rifle,
                Score {
                    cleared: 10,
                    held: 5,
                    ..score
                }
            )
            .unwrap()
        );
        assert_eq!(
            Book::load(&path).unwrap().best(Course::Sweep, Kind::Pistol),
            1367
        );
        assert!(
            book.submit(
                &path,
                Course::Snap,
                Kind::Rifle,
                Score {
                    cleared: 7,
                    ..score
                }
            )
            .is_err()
        );
        fs::write(&path, "damaged").unwrap();
        assert!(book.submit(&path, Course::Sweep, Kind::Smg, score).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "damaged");
        fs::remove_dir_all(dir).unwrap();
    }

    fn labeled(out: FullOutput, rect: Rect, label: &str) -> Pos2 {
        let mut found = None;
        let mut trace = vec![];
        for s in out.shapes {
            if let Shape::Text(t) = s.shape {
                let bounds = Rect::from_min_size(t.pos, t.galley.size());
                let actual = t.galley.text().trim();
                trace.push((actual.to_owned(), bounds));
                if actual.starts_with(label)
                    && rect.intersect(s.clip_rect).expand(1.).contains_rect(bounds)
                {
                    found = Some(bounds.center());
                }
            }
        }
        found.unwrap_or_else(|| panic!("Missing {label} at {rect:?}. Bounds {trace:?}"))
    }
    fn click(pos: Pos2) -> Vec<Event> {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(pos), button(true), button(false)]
    }
    #[test]
    fn start_select_and_retry_at_supported_sizes() {
        let path = Path::new("../../assets");
        let mut l = Level::load(path).unwrap();
        for (w, h) in [
            (640_f32, 360_f32),
            (800., 600.),
            (1280., 720.),
            (1920., 1080.),
        ] {
            let zoom = (w / 1030.).min(h / 645.).clamp(0.5, 1.55);
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(w, h) / zoom);
            let ctx = Context::default();
            configure(&ctx, path).unwrap();
            let mut now = 0.;
            let mut input = |events| {
                now += 1. / 30.;
                RawInput {
                    screen_rect: Some(rect),
                    events,
                    time: Some(now),
                    ..Default::default()
                }
            };
            let mut front = Front::default();
            let mut prefs = Prefs::default();
            let mut started = false;
            {
                let mut draw = |events| {
                    ctx.run(input(events), |ctx| {
                        started |=
                            matches!(front.panel(ctx, &mut prefs, &l), Some(Choice::Practice));
                    })
                };
                for label in ["Упражнения", "Сигнал", "Aster 9", "Начать серию"]
                {
                    for _ in 0..6 {
                        let _ = draw(vec![]);
                    }
                    let pos = labeled(draw(vec![]), rect, label);
                    let _ = draw(vec![Event::PointerMoved(pos)]);
                    let _ = draw(click(pos));
                }
            }
            assert!(front.tab == Tab::Drills && started);
            assert_eq!(front.drills.course, Course::Signal);
            assert_eq!(front.drills.gun, Kind::Pistol);
            let mut range = Range::new(&l);
            let normal = std::mem::replace(&mut l.world, practice::load_world(path).unwrap());
            let trial = Trial::new(&l, &mut range, Course::Signal, Kind::Pistol, 52).unwrap();
            let mut session = Session {
                normal,
                trial,
                best: 456,
                record: false,
                unsaved: false,
                results: [None; ROUNDS],
            };
            session.trial.stage = Stage::Done;
            let mut result = None;
            {
                let mut draw = |events| {
                    ctx.run(input(events), |ctx| {
                        if let Some(action) = session.result(ctx, &l) {
                            result = Some(action);
                        }
                    })
                };
                for _ in 0..7 {
                    let _ = draw(vec![]);
                }
                labeled(draw(vec![]), rect, "Упражнения");
                let pos = labeled(draw(vec![]), rect, "Ещё раз");
                let _ = draw(vec![Event::PointerMoved(pos)]);
                let _ = draw(click(pos));
            }
            assert!(matches!(result, Some(ResultAction::Retry)));
            session.retry(&l, &mut range).unwrap();
            assert_eq!(session.trial.stage, Stage::Wait);
            assert_eq!(range.player.kit.kind(), Kind::Pistol);
            l.world = session.normal;
            assert_eq!(Range::new(&l).targets.len(), 9);
        }
    }
}
