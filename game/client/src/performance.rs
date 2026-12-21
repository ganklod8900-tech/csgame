//! The render panel, match telemetry and feed share the same vertical layout.
use bw_session::{Live, MatchKind, View};
use egui::*;
use tide_profiler::Report;
use tide_renderer::Stats;
use tide_ui::*;

const WIDTH: f32 = 222.;
const TOP: f32 = 57.;
const STEP: f32 = 17.5;
const INSET: f32 = 9.;
const GAP: f32 = 6.;
const RENDER_ROWS: usize = 14;

pub fn scale(screen: Rect) -> f32 {
    (screen.height() / 800.).clamp(0.72, 1.75)
}
const fn height(n: usize) -> f32 {
    n as f32 * STEP + INSET * 2.
}
fn panel(p: &Painter, right: f32, u: f32, y: f32, rows: &[(&str, String)], accent: Color32) -> f32 {
    let r = Rect::from_min_size(
        pos2(right - (WIDTH + 24.) * u, y * u),
        vec2(WIDTH, height(rows.len())) * u,
    );
    block(p, r, glass(225));
    p.rect_filled(
        Rect::from_min_size(r.min, vec2(2. * u, r.height())),
        0.,
        accent,
    );
    for (i, (label, value)) in rows.iter().enumerate() {
        let yy = r.top() + (INSET + (i as f32 + 0.5) * STEP) * u;
        let font = mono(13. * u);
        let fg = if i == 0 { accent } else { PAPER };
        text(
            p,
            pos2(r.left() + 12. * u, yy),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            DIM,
        );
        text(
            p,
            pos2(r.right() - 11. * u, yy),
            Align2::RIGHT_CENTER,
            value,
            font,
            fg,
        );
    }
    y + height(rows.len()) + GAP
}
pub fn render(p: &Painter, right: f32, u: f32, report: Report, stats: Stats) {
    let low = |v: Option<f32>| v.map_or_else(|| "—".into(), |x| format!("{x:.1} FPS"));
    let mem = |v: Option<u64>| v.map_or_else(|| "—".into(), |x| format!("{x} MiB"));
    let tex = stats.textures;
    let rows: [(&str, String); RENDER_ROWS] = [
        ("FRAME", format!("{:.2} ms", report.mean_ms)),
        ("CPU WALL", format!("{:.2} ms", report.cpu_ms)),
        (
            "CPU THREAD",
            report
                .thread_ms
                .map_or_else(|| "—".into(), |x| format!("{x:.2} ms")),
        ),
        (
            "GPU",
            report
                .gpu_ms
                .map_or_else(|| "—".into(), |x| format!("{x:.2} ms")),
        ),
        ("1% LOW", low(report.low_1)),
        ("0.1% LOW", low(report.low_01)),
        ("DRAWS", stats.calls.to_string()),
        ("CULLED", stats.culled.to_string()),
        (
            "CELLS",
            format!("{}/{}/{}", stats.cells[0], stats.cells[1], stats.cells[2]),
        ),
        ("RAM", mem(report.ram_mib)),
        ("VRAM", mem(stats.local_bytes.map(|v| v / 1048576))),
        (
            "MESHES",
            format!("{:.1} MiB", stats.mesh_bytes as f32 / 1048576.),
        ),
        (
            "TEXTURES",
            format!("{}/{}   Q {}", tex.loaded, tex.total, tex.queue),
        ),
        (
            "UPLOAD",
            format!("{} KiB   E {}", tex.uploaded_bytes / 1024, tex.errors),
        ),
    ];
    panel(p, right, u, TOP, &rows, MINT);
}
/// Returns the first free HUD row, in logical units, for the elimination feed.
pub fn network(p: &Painter, right: f32, u: f32, v: &View, live: Option<&Live>) -> f32 {
    let y = TOP + height(RENDER_ROWS) + GAP;
    let Some(live) = live else { return y };
    let s = &v.stats;
    let local = matches!(live.kind, MatchKind::Local(..));
    let label = if local { "LOCAL" } else { "SRV PEAK" };
    let mut rows = vec![(label, format!("{} Hz  {:.2} ms", v.rules.hz, s.tick_ms))];
    if !local {
        rows.extend([
            (
                "RTT / JIT",
                format!("{:.1} / {:.1} ms", s.ping_ms, s.jitter_ms),
            ),
            ("LOSS", format!("{:.1}%", s.loss * 100.)),
        ]);
        if let Some(radio) = &live.radio
            && v.rules.mode != bw_modes::Mode::Deathmatch
        {
            let r = radio.stats();
            rows.push(("PTT TX/RX", format!("{} / {}", r.sent, r.received)));
            rows.push((
                "Q DROP",
                format!("{} / {}", r.capture_overflows, r.playback_overflows),
            ));
        }
    }
    panel(p, right, u, y, &rows, Color32::from_rgb(134, 202, 255))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_network_and_five_eliminations_fit_above_ammo() {
        for (w, h) in [
            (640., 360.),
            (800., 450.),
            (960., 540.),
            (1280., 720.),
            (1920., 1080.),
            (3840., 2160.),
        ] {
            let zoom = (w / 1030_f32).min(h / 645.).clamp(0.5, 1.55);
            let r = Rect::from_min_size(Pos2::ZERO, vec2(w, h) / zoom);
            let u = scale(r);
            let feed = TOP + height(RENDER_ROWS) + GAP + height(5) + GAP;
            assert!((feed + 33. * 5. + 92.) * u < r.height());
            assert!((WIDTH + 24. + 163.) * u < r.width() * 0.5);
        }
    }
}
