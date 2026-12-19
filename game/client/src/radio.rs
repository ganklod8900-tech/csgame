//! UI owns the push-to-talk key. A match owns the right to transmit.
use crate::{Game, Page};
use bw_modes::Mode;
use bw_session::{Live, View};
use egui::*;
use tide_audio::Microphone;
use tide_ui::*;

impl Game {
    pub(super) fn push_to_talk(&mut self, pressed: bool) {
        if !pressed {
            self.mic.release();
            return;
        }
        if self.page != Page::Play || !self.g.window.has_focus() || !self.input.captured {
            return;
        }
        let (Some(live), Some(view)) = (&self.live, &self.view) else {
            return;
        };
        if !matches!(live.kind, bw_session::MatchKind::Remote(_))
            || view.rules.mode == Mode::Deathmatch
        {
            self.log
                .alert("Радиосвязь доступна в командном сетевом матче");
            return;
        }
        let Some(radio) = &live.radio else {
            self.log.alert("Недоступно устройство звука");
            return;
        };
        if !self.prefs.microphone {
            self.log
                .alert("Чтобы говорить, включите микрофон в F2 / Звук");
            return;
        }
        if self.mic.held() {
            return;
        }
        let Some(source) = radio.begin(view.id) else {
            self.log.alert("Дождитесь подключения к отряду");
            return;
        };
        if let Err(e) = self.mic.press(source) {
            tracing::warn!("radio input: {e}");
            self.log.alert("Не удалось включить микрофон");
        }
    }
}

pub fn indicators(ctx: &Context, live: &Live, view: &View, mic: &Microphone) {
    let Some(radio) = &live.radio else { return };
    let bits = radio.output.active();
    if bits == 0 && !mic.held() {
        return;
    }
    let screen = ctx.content_rect();
    let u = (screen.height() / 800.).clamp(0.72, 1.75);
    let p = ctx.layer_painter(LayerId::new(Order::Background, Id::new("squad-radio")));
    let mut i = 0;
    let mut row = |label: &str, color: Color32| {
        let at = pos2(24., 243. + i as f32 * 30.) * u;
        let r = Rect::from_min_size(at, vec2(218., 26.) * u);
        block(&p, r, glass(224));
        for (n, h) in [6., 14., 9., 4.].iter().enumerate() {
            let center = pos2(r.left() + (10. + n as f32 * 3.7) * u, r.center().y);
            p.rect_filled(Rect::from_center_size(center, vec2(2., *h) * u), 1., color);
        }
        text(
            &p.with_clip_rect(r),
            r.left_center() + vec2(31. * u, 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13. * u),
            color,
        );
        i += 1;
    };
    if mic.held() {
        if mic.failed() {
            row("МИКРОФОН НЕДОСТУПЕН", ORANGE)
        } else if mic.transmitting() {
            row("ЭФИР   /   ОТРЯД", MINT)
        } else {
            row("ПОДКЛЮЧЕНИЕ", DIM)
        }
    }
    for player in &view.frame.players {
        let id = player.id as usize;
        if id != view.id && id / 5 == view.id / 5 && bits & (1 << id) != 0 {
            row(&player.name, PAPER);
        }
    }
}
