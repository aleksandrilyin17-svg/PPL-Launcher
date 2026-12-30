//! New Year Fireworks Overlay powered directly in-process by `ppl_core_lib::fireworks`.

use egui::{Color32, Painter, Pos2, Rect, Stroke};
use ppl_core_lib::fireworks::{FireworksEngine, ROCKET_OUT_STRIDE, SPARK_OUT_STRIDE, TRAIL_LEN};

const MAX_ROCKETS: usize = 12;
const MAX_SPARKS: usize = 512;

const PALETTE: [(u8, u8, u8); 7] = [
    (250, 204, 21),  // Gold
    (52, 211, 153),  // Emerald
    (251, 113, 133), // Coral Rose
    (56, 189, 248),  // Ice Sky
    (251, 146, 60),  // Warm Amber
    (192, 132, 252), // Festive Violet
    (134, 239, 172), // Bright Mint
];

pub struct FireworksUi {
    engine: FireworksEngine,
    active: bool,
    rockets_buf: Vec<f64>,
    sparks_buf: Vec<f64>,
}

impl FireworksUi {
    pub fn new() -> Self {
        let seed = ppl_core_lib::win32_util::utc_now_unix_ms() as u64 ^ 0x5EED_2027;
        Self {
            engine: FireworksEngine::new(seed),
            active: false,
            rockets_buf: vec![0.0; MAX_ROCKETS * ROCKET_OUT_STRIDE],
            sparks_buf: vec![0.0; MAX_SPARKS * SPARK_OUT_STRIDE],
        }
    }

    pub fn set_active(&mut self, active: bool) {
        if self.active != active {
            self.active = active;
            if !active {
                self.engine.reset();
            }
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn prewarm(&mut self, w: f32, h: f32) {
        self.active = true;
        self.engine.prewarm(w as f64, h as f64);
    }

    pub fn step_and_paint(&mut self, painter: &Painter, rect: Rect, dt: f64) {
        if !self.active || rect.width() < 100.0 || rect.height() < 100.0 {
            return;
        }
        if dt > 0.0 {
            self.engine.step(dt.clamp(0.004, 0.05), rect.width() as f64, rect.height() as f64);
        }
        let (rc, sc) = self.engine.pack_output(
            &mut self.rockets_buf,
            MAX_ROCKETS,
            &mut self.sparks_buf,
            MAX_SPARKS,
        );
        let ox = rect.left();
        let oy = rect.top();
        let clip = painter.with_clip_rect(rect);

        // Draw rising rockets + smooth fading trails
        // Stride: [0] x, [1] y, [2] color_idx, [3] trail_count, [4..14] trail_x[10], [14..24] trail_y[10]
        for i in 0..rc {
            let b = i * ROCKET_OUT_STRIDE;
            let x = ox + self.rockets_buf[b] as f32;
            let y = oy + self.rockets_buf[b + 1] as f32;
            let cidx = (self.rockets_buf[b + 2].round().max(0.0) as usize) % PALETTE.len();
            let (r, g, bl) = PALETTE[cidx];
            let trail_n = (self.rockets_buf[b + 3].round().max(0.0) as usize).min(TRAIL_LEN);

            let mut prev = Pos2::new(x, y);
            for t in (0..trail_n).rev() {
                let tx = ox + self.rockets_buf[b + 4 + t] as f32;
                let ty = oy + self.rockets_buf[b + 14 + t] as f32;
                let pt = Pos2::new(tx, ty);
                let frac = (t + 1) as f32 / trail_n.max(1) as f32;
                let alpha = (frac * 195.0) as u8;
                clip.line_segment(
                    [prev, pt],
                    Stroke::new(2.2_f32 * frac + 0.6_f32, Color32::from_rgba_unmultiplied(r, g, bl, alpha)),
                );
                prev = pt;
            }
            clip.circle_filled(
                Pos2::new(x, y),
                5.0,
                Color32::from_rgba_unmultiplied(r, g, bl, 115),
            );
            clip.circle_filled(Pos2::new(x, y), 2.3, Color32::from_rgb(255, 252, 235));
        }

        // Draw radiant burst sparks
        // Stride: [0] x, [1] y, [2] prev_x, [3] prev_y, [4] life, [5] max_life, [6] size, [7] color_idx, [8] twinkle
        for i in 0..sc {
            let b = i * SPARK_OUT_STRIDE;
            let x = ox + self.sparks_buf[b] as f32;
            let y = oy + self.sparks_buf[b + 1] as f32;
            let px = ox + self.sparks_buf[b + 2] as f32;
            let py = oy + self.sparks_buf[b + 3] as f32;
            let life = self.sparks_buf[b + 4] as f32;
            let max_life = (self.sparks_buf[b + 5] as f32).max(0.05);
            let size = (self.sparks_buf[b + 6] as f32).clamp(1.0, 4.0);
            let cidx = (self.sparks_buf[b + 7].round().max(0.0) as usize) % PALETTE.len();
            let twinkle = self.sparks_buf[b + 8] > 0.5;
            let (r, g, bl) = PALETTE[cidx];

            let life_frac = (life / max_life).clamp(0.0, 1.0);
            let tw = if twinkle { 0.72 + 0.28 * (life * 28.0).sin().abs() } else { 1.0 };
            let alpha = (life_frac.powf(0.7) * tw * 245.0).clamp(0.0, 255.0) as u8;
            if alpha < 8 {
                continue;
            }

            let col = Color32::from_rgba_unmultiplied(r, g, bl, alpha);
            clip.line_segment(
                [Pos2::new(px, py), Pos2::new(x, y)],
                Stroke::new((size * 0.85).max(1.1_f32), Color32::from_rgba_unmultiplied(r, g, bl, (alpha as f32 * 0.72) as u8)),
            );
            clip.circle_filled(
                Pos2::new(x, y),
                size * 2.1,
                Color32::from_rgba_unmultiplied(r, g, bl, (alpha as f32 * 0.24) as u8),
            );
            clip.circle_filled(Pos2::new(x, y), size * 0.9, col);
        }
    }
}
