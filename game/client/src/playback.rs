//! Independent playback clock. The recording rate never caps rendering FPS.
use anyhow::Result;
use bw_session::View;
use bw_shared::{Level, replay::Timeline, wire::Notice};
use egui::*;
use std::{path::Path, time::Instant};
use tide_input::{Input, Key};
use tide_ui::*;
const RATES: [f32; 5] = [0.25, 0.5, 1., 2., 4.];

pub struct Playback {
    timeline: Timeline,
    time: f32,
    pub paused: bool,
    id: usize,
    speed: usize,
    pub step: f32,
    initial: bool,
}
impl Playback {
    pub fn new(path: &Path, level: &Level) -> Result<Self> {
        Ok(Self {
            timeline: Timeline::open(path, level)?,
            time: 0.,
            paused: false,
            id: 0,
            speed: 2,
            step: 0.,
            initial: true,
        })
    }
    pub fn read(
        &mut self,
        input: &mut Input,
        real: f32,
        playing: bool,
        notes: &mut Vec<Notice>,
    ) -> Result<(View, bool)> {
        let end = self.timeline.duration();
        let previous = (self.paused, self.id, self.speed);
        let mut seek = false;
        let mut change = false;
        if playing {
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
        self.step = if !self.initial && playing && !self.paused && !seek {
            real.min(0.5) * RATES[self.speed]
        } else {
            0.
        };
        self.time = (self.time + self.step).min(end);
        if self.time >= end {
            self.paused = true;
        }
        let frame = self
            .timeline
            .frame(self.time, seek, |e| notes.push(Notice::Event(e)))?;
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
                instant: Instant::now(),
            },
            seek || change,
        ))
    }
    pub fn overlay(&self, ctx: &Context, name: &str) {
        let screen = ctx.content_rect();
        let paint = ctx.layer_painter(LayerId::new(
            Order::Background,
            Id::new("replay-controller"),
        ));
        let width = (screen.width() - 454.).clamp(325., 480.);
        let r = Rect::from_center_size(
            pos2(screen.center().x, screen.bottom() - 48.),
            vec2(width, 63.),
        );
        block(&paint, r, glass(223));
        let stamp = |s: f32| format!("{:02}:{:02}", s as usize / 60, s as usize % 60);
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
        paint.circle_filled(
            slider.left_center() + vec2(slider.width() * fraction, 0.),
            4.,
            MINT,
        );
        text(
            &paint,
            r.left_bottom() + vec2(14., -14.),
            Align2::LEFT_CENTER,
            format!("V   /   {name}"),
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
