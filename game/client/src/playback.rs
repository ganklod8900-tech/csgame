//! Independent playback clock. The recording rate never caps rendering FPS.
mod camera;
mod capture;
mod cuts;
pub use capture::Pose;
pub use cuts::Sequence;
mod review;
mod tactical;
use super::Page;
use anyhow::Result;
use bw_session::View;
use bw_shared::{Level, replay::Timeline, wire::Notice};
pub use camera::{Director, Lens};
use egui::*;
use review::Review;
use std::{path::Path, time::Instant};
use tide_input::{Input, Key};
use tide_ui::*;
const RATES: [f32; 5] = [0.25, 0.5, 1., 2., 4.];

fn stamp(s: f32) -> String {
    format!("{:02}:{:02}", s as usize / 60, s as usize % 60)
}

pub struct Playback {
    pub director: Director,
    trails: tactical::Trails,
    review: Review,
    timeline: Timeline,
    time: f32,
    pub paused: bool,
    id: usize,
    speed: usize,
    pub step: f32,
    initial: bool,
    capture: Option<cuts::Queue>,
    pub clean: bool,
    pov: Option<usize>,
}
impl Playback {
    pub fn new(path: &Path, level: &Level) -> Result<Self> {
        let timeline = Timeline::open(path, level)?;
        let review = Review::new(timeline.index(path)?);
        Ok(Self {
            director: Director::new(Lens::Player),
            trails: Default::default(),
            review,
            timeline,
            time: 0.,
            paused: false,
            id: 0,
            speed: 2,
            step: 0.,
            initial: true,
            capture: None,
            clean: false,
            pov: None,
        })
    }
    pub fn start(mut self, args: &super::Args) -> Result<Self> {
        self.director = Director::new(args.lens.unwrap_or_default());
        self.pov = args.pov;
        self.id = args.pov.unwrap_or(1) - 1;
        if let Some(pose) = args.pose {
            self.director.place(pose.0);
        }
        if args.movie.is_some() {
            self.capture = Some(cuts::Queue::new(args, self.timeline.duration())?);
        } else if let Some(t) = args.seek {
            self.time = t.min(self.timeline.duration());
            self.paused = true;
        }
        Ok(self)
    }
    pub fn time(&self) -> f32 {
        self.time
    }
    pub fn map(&self) -> bool {
        self.director.mode() == Lens::Map
    }
    pub fn map_layer(&self, ctx: &Context, view: &View, level: &Level, camera: tide_core::Camera) {
        tactical::draw(ctx, view, level, camera, &self.trails);
    }
    pub fn read(
        &mut self,
        input: &mut Input,
        real: f32,
        page: Page,
        notes: &mut Vec<Notice>,
    ) -> Result<(View, bool)> {
        let playing = page == Page::Play;
        let end = self.timeline.duration();
        let previous = (self.paused, self.id, self.speed);
        let mut seek = self.initial && self.time > 0.;
        let mut change = false;
        if let Some(jump) = self.review.update() {
            self.time = jump.time.clamp(0., end);
            if let Some(id) = jump.camera {
                self.id = id;
                self.director.focus();
            }
            seek = true;
            self.paused = !playing;
        }
        if playing || page == Page::Review {
            for (key, forward) in [(Key::PageUp, false), (Key::PageDown, true)] {
                if input.take(key)
                    && let Some(t) = self.review.round(self.time, forward)
                {
                    self.time = t;
                    seek = true;
                }
            }
        }
        if playing {
            if input.take(Key::End) {
                self.time = end;
                seek = true;
            }
            if input.take(Key::Space) {
                if self.time >= end && self.paused {
                    self.time = 0.;
                    seek = true;
                }
                self.paused = !self.paused;
            }
            for (key, delta) in [(Key::ArrowLeft, -5.), (Key::ArrowRight, 5.)] {
                if input.take(key) {
                    self.time = (self.time + delta).clamp(0., end);
                    seek = true;
                }
            }
            if input.take(Key::Home) {
                self.time = 0.;
                seek = true;
            }
            if input.take(Key::ArrowUp) {
                self.speed = (self.speed + 1).min(RATES.len() - 1);
            }
            if input.take(Key::ArrowDown) {
                self.speed = self.speed.saturating_sub(1);
            }
            change = input.take(Key::KeyV);
        }
        if let Some(capture) = &mut self.capture {
            let (begin, t, dt, cam) = capture.next()?;
            if let Some(shot) = begin {
                seek = !self.initial || t > 0.;
                self.paused = false;
                self.director = Director::new(shot.camera);
                if let Some(pose) = shot.pose {
                    self.director.place(pose.0);
                }
                self.id = shot.pov.unwrap_or(1) - 1;
                self.pov = shot.pov;
                self.clean = shot.clean;
            }
            self.time = t;
            self.step = dt;
            if let Some(cam) = cam {
                self.director.place(cam);
            }
        } else {
            self.step = if !self.initial && playing && !self.paused && !seek {
                real.min(0.5) * RATES[self.speed]
            } else {
                0.
            };
            self.time = (self.time + self.step).min(end);
        }
        if self.time >= end {
            self.paused = true;
        }
        let frame = self.timeline.sampled_frame(
            self.time,
            seek,
            tactical::COUNT,
            |frame, t, reset| self.trails.sample(frame, t, reset),
            |e| notes.push(Notice::Event(e)),
        )?;
        if playing {
            for (slot, key) in [
                Key::Digit1,
                Key::Digit2,
                Key::Digit3,
                Key::Digit4,
                Key::Digit5,
                Key::Digit6,
                Key::Digit7,
                Key::Digit8,
                Key::Digit9,
                Key::Digit0,
            ]
            .into_iter()
            .enumerate()
            {
                if input.take(key) && !frame.players[slot].name.is_empty() {
                    self.id = slot;
                    self.director.focus();
                }
            }
        }
        if change {
            self.director.focus();
        }
        if (self.initial || self.capture.is_some())
            && let Some(pov) = self.pov
        {
            anyhow::ensure!(
                !frame.players[pov - 1].name.is_empty(),
                "Empty replay slot {pov} at {:.3}s",
                self.time
            );
        }
        if change || frame.players[self.id].name.is_empty() {
            for _ in 0..10 {
                self.id = (self.id + 1) % 10;
                if !frame.players[self.id].name.is_empty() {
                    break;
                }
            }
        }
        if seek || previous != (self.paused, self.id, self.speed) {
            tracing::info!(
                time = self.time,
                speed = RATES[self.speed],
                paused = self.paused,
                id = self.id,
                "replay controls"
            );
        }
        self.initial = false;
        Ok((
            View {
                id: self.id,
                frame,
                visible: [true; 10],
                rules: self.timeline.rules(),
                stats: Default::default(),
                waiting_for: 0,
                marks: Default::default(),
                instant: Instant::now(),
            },
            seek || change || previous.1 != self.id,
        ))
    }
    pub fn overlay(&mut self, ctx: &Context, name: &str, level: &Level, page: &mut Page) {
        if *page == Page::Review {
            self.review
                .show(ctx, level, self.time, self.timeline.duration(), page);
            return;
        }
        if *page != Page::Play {
            return;
        }
        let screen = ctx.content_rect();
        let paint = ctx.layer_painter(LayerId::new(
            Order::Background,
            Id::new("replay-controller"),
        ));
        let width = if self.map() {
            (screen.width() - 20.).min(520.)
        } else {
            (screen.width() - 454.).clamp(325., 480.)
        };
        let r = Rect::from_center_size(
            pos2(
                screen.center().x,
                screen.bottom() - if self.map() { 42. } else { 48. },
            ),
            vec2(width, 63.),
        );
        block(&paint, r, glass(223));
        let mode = self.director.mode();
        let hint = match mode {
            Lens::Player => "C   КАМЕРА      M   КАРТА",
            Lens::Follow => "C   СЛЕДОВАНИЕ     МЫШЬ   ОБЗОР     M   КАРТА",
            Lens::Free => "C   ПОЛЁТ    WASD   ХОД    Q / E   ВЫСОТА    M   КАРТА",
            Lens::Map => "M   НАЗАД      1 — 0   ВИД ИГРОКА      СЛЕД   3 С",
        };
        let tip = Rect::from_min_size(r.left_top() - vec2(0., 23.), vec2(width, 21.));
        block(&paint, tip, glass(201));
        text(
            &paint,
            tip.center(),
            Align2::CENTER_CENTER,
            hint,
            mono(if width < 384. { 9.5 } else { 11. }),
            DIM,
        );
        let duration = self.timeline.duration();
        let fraction = self.time / duration.max(0.001);
        let status = if self.time >= duration {
            "КОНЕЦ"
        } else if self.paused {
            "ПАУЗА"
        } else {
            "ПОВТОР"
        };
        text(
            &paint,
            r.left_top() + vec2(14., 17.),
            Align2::LEFT_CENTER,
            format!("{}    ×{}", status, RATES[self.speed]),
            mono(14.),
            MINT,
        );
        text(
            &paint,
            r.right_top() + vec2(-14., 17.),
            Align2::RIGHT_CENTER,
            format!("{} / {}", stamp(self.time), stamp(duration)),
            mono(13.),
            PAPER,
        );
        text(
            &paint,
            pos2(r.center().x, r.top() + 17.),
            Align2::CENTER_CENTER,
            "T   СОБЫТИЯ",
            title(14.),
            MINT,
        );
        let slider = Rect::from_min_size(
            pos2(r.left() + 14., r.center().y),
            vec2(r.width() - 28., 3.),
        );
        block(&paint, slider, DIM.gamma_multiply(0.35));
        block(
            &paint,
            Rect::from_min_size(slider.min, vec2(slider.width() * fraction, 3.)),
            MINT,
        );
        self.review.marks(&paint, slider, duration);
        paint.circle_filled(
            slider.left_center() + vec2(slider.width() * fraction, 0.),
            4.,
            MINT,
        );
        text(
            &paint.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(156., 0.))),
            r.left_bottom() + vec2(14., -14.),
            Align2::LEFT_CENTER,
            if self.map() {
                "ОБЗОР КАРТЫ".into()
            } else {
                format!("V   /   {name}")
            },
            FontId::proportional(13.),
            PAPER,
        );
        let right = r.right_bottom() + vec2(-14., -14.);
        for (direction, offset) in [
            (Vec2::LEFT, 128.),
            (Vec2::RIGHT, 111.),
            (Vec2::UP, 76.),
            (Vec2::DOWN, 63.),
        ] {
            paint.arrow(
                right - vec2(offset, 0.) - direction * 5.,
                direction * 10.,
                Stroke::new(1.3f32, MINT),
            );
        }
        for (offset, label) in [(87., "5 с"), (0., "темп")] {
            text(
                &paint,
                right - vec2(offset, 0.),
                Align2::RIGHT_CENTER,
                label,
                FontId::proportional(12.),
                DIM,
            );
        }
    }
}
