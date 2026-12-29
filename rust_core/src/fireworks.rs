/// Zero-allocation Structure-of-Arrays (SoA) particle engine for New Year fireworks.
/// Replaces OOP Rocket/Spark objects with flat cache-friendly arrays stepped in Rust.

use std::f64::consts::PI;

pub const MAX_ROCKETS: usize = 12;
pub const TRAIL_LEN: usize = 10;
pub const MAX_SPARKS: usize = 512;
pub const PALETTE_LEN: usize = 7;

/// Flat packed stride per active rocket output (24 f64):
///   [0] x, [1] y, [2] color_idx, [3] trail_count, [4..14] trail_x[10], [14..24] trail_y[10]
pub const ROCKET_OUT_STRIDE: usize = 24;

/// Flat packed stride per active spark output (9 f64):
///   [0] x, [1] y, [2] prev_x, [3] prev_y, [4] life, [5] max_life, [6] size, [7] color_idx, [8] twinkle
pub const SPARK_OUT_STRIDE: usize = 9;

struct XorShift64(u64);

impl XorShift64 {
    #[inline(always)]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    #[inline(always)]
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / 9007199254740992.0)
    }

    #[inline(always)]
    fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }
}

/// Structure-of-Arrays (SoA) arena for rockets & sparks — zero heap allocations during simulation!
pub struct FireworksEngine {
    rng: XorShift64,
    spawn_cooldown: f64,
    side_toggle: u32,

    // Rockets SoA
    r_count: usize,
    r_x: [f64; MAX_ROCKETS],
    r_y: [f64; MAX_ROCKETS],
    r_vx: [f64; MAX_ROCKETS],
    r_vy: [f64; MAX_ROCKETS],
    r_target_y: [f64; MAX_ROCKETS],
    r_color: [u8; MAX_ROCKETS],
    r_trail_count: [u8; MAX_ROCKETS],
    r_trail_x: [[f64; TRAIL_LEN]; MAX_ROCKETS],
    r_trail_y: [[f64; TRAIL_LEN]; MAX_ROCKETS],

    // Sparks SoA
    s_count: usize,
    s_x: [f64; MAX_SPARKS],
    s_y: [f64; MAX_SPARKS],
    s_prev_x: [f64; MAX_SPARKS],
    s_prev_y: [f64; MAX_SPARKS],
    s_vx: [f64; MAX_SPARKS],
    s_vy: [f64; MAX_SPARKS],
    s_life: [f64; MAX_SPARKS],
    s_max_life: [f64; MAX_SPARKS],
    s_size: [f64; MAX_SPARKS],
    s_color: [u8; MAX_SPARKS],
    s_twinkle: [u8; MAX_SPARKS],
}

impl FireworksEngine {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: XorShift64(if seed == 0 { 20270101 } else { seed }),
            spawn_cooldown: 0.05,
            side_toggle: 0,
            r_count: 0,
            r_x: [0.0; MAX_ROCKETS],
            r_y: [0.0; MAX_ROCKETS],
            r_vx: [0.0; MAX_ROCKETS],
            r_vy: [0.0; MAX_ROCKETS],
            r_target_y: [0.0; MAX_ROCKETS],
            r_color: [0; MAX_ROCKETS],
            r_trail_count: [0; MAX_ROCKETS],
            r_trail_x: [[0.0; TRAIL_LEN]; MAX_ROCKETS],
            r_trail_y: [[0.0; TRAIL_LEN]; MAX_ROCKETS],
            s_count: 0,
            s_x: [0.0; MAX_SPARKS],
            s_y: [0.0; MAX_SPARKS],
            s_prev_x: [0.0; MAX_SPARKS],
            s_prev_y: [0.0; MAX_SPARKS],
            s_vx: [0.0; MAX_SPARKS],
            s_vy: [0.0; MAX_SPARKS],
            s_life: [0.0; MAX_SPARKS],
            s_max_life: [0.0; MAX_SPARKS],
            s_size: [0.0; MAX_SPARKS],
            s_color: [0; MAX_SPARKS],
            s_twinkle: [0; MAX_SPARKS],
        }
    }

    pub fn reset(&mut self) {
        self.r_count = 0;
        self.s_count = 0;
        self.spawn_cooldown = 0.05;
        self.side_toggle = 0;
    }

    pub fn prewarm(&mut self, mut w: f64, mut h: f64) {
        if w < 100.0 { w = 1120.0; }
        if h < 100.0 { h = 680.0; }
        self.reset();
        self.rng = XorShift64(20270101);
        self.spawn_cooldown = 0.0;

        self.spawn_rocket_exact(false, w, h, 0.14, 0.24, 1);
        self.spawn_rocket_exact(true, w, h, 0.86, 0.22, 0);
        for _ in 0..48 {
            self.step(1.0 / 60.0, w, h);
        }
        self.spawn_rocket_exact(false, w, h, 0.26, 0.36, 2);
        self.spawn_rocket_exact(true, w, h, 0.74, 0.34, 3);
        for _ in 0..42 {
            self.step(1.0 / 60.0, w, h);
        }
        self.spawn_rocket_exact(false, w, h, 0.12, 0.28, 0);
        self.spawn_rocket_exact(true, w, h, 0.88, 0.26, 1);
        for _ in 0..20 {
            self.step(1.0 / 60.0, w, h);
        }
    }

    fn spawn_rocket(&mut self, from_right: bool, w: f64, h: f64, color: u8) {
        let tx = if from_right {
            0.72 + self.rng.next_f64() * 0.22
        } else {
            0.06 + self.rng.next_f64() * 0.22
        };
        let ty = 0.14 + self.rng.next_f64() * 0.28;
        self.spawn_rocket_exact(from_right, w, h, tx, ty, color);
    }

    fn spawn_rocket_exact(&mut self, from_right: bool, w: f64, h: f64, tx_frac: f64, ty_frac: f64, color: u8) {
        if self.r_count >= MAX_ROCKETS {
            return;
        }
        let i = self.r_count;
        let sx = if from_right {
            w * (0.94 + self.rng.next_f64() * 0.045)
        } else {
            w * (0.015 + self.rng.next_f64() * 0.045)
        };
        let sy = h * (0.78 + self.rng.next_f64() * 0.18);
        let tx = w * tx_frac;
        let ty = h * ty_frac;
        let ft = 0.58 + self.rng.next_f64() * 0.20;

        self.r_x[i] = sx;
        self.r_y[i] = sy;
        self.r_target_y[i] = ty;
        self.r_vx[i] = (tx - sx) / ft;
        self.r_vy[i] = (ty - sy - 0.5 * 235.0 * ft * ft) / ft;
        self.r_color[i] = color % (PALETTE_LEN as u8);
        self.r_trail_count[i] = 0;
        self.r_count += 1;
    }

    fn explode_rocket(&mut self, rx: f64, ry: f64, primary_color: u8) {
        let count = 36 + self.rng.next_usize(12);
        let secondary = ((primary_color as usize) + 1 + self.rng.next_usize(2)) % PALETTE_LEN;
        let base_speed = 165.0 + self.rng.next_f64() * 75.0;

        for k in 0..count {
            if self.s_count >= MAX_SPARKS {
                break;
            }
            let idx = self.s_count;
            let angle = (PI * 2.0 * (k as f64)) / (count as f64) + (self.rng.next_f64() - 0.5) * 0.22;
            let tier = if k % 4 == 0 {
                0.30 + self.rng.next_f64() * 0.28
            } else if k % 2 == 0 {
                0.65 + self.rng.next_f64() * 0.30
            } else {
                0.95 + self.rng.next_f64() * 0.42
            };
            let spd = base_speed * tier;
            let max_life = 0.92 + self.rng.next_f64() * 0.58;

            self.s_x[idx] = rx;
            self.s_y[idx] = ry;
            self.s_prev_x[idx] = rx;
            self.s_prev_y[idx] = ry;
            self.s_vx[idx] = angle.cos() * spd;
            self.s_vy[idx] = angle.sin() * spd - 14.0;
            self.s_max_life[idx] = max_life;
            self.s_life[idx] = max_life;
            self.s_size[idx] = if k % 4 == 0 { 1.5 } else { 1.9 + self.rng.next_f64() };
            self.s_color[idx] = if k % 3 == 0 { secondary as u8 } else { primary_color };
            self.s_twinkle[idx] = if k % 2 == 0 { 1 } else { 0 };
            self.s_count += 1;
        }
    }

    pub fn step(&mut self, raw_dt: f64, w: f64, h: f64) {
        let dt = raw_dt.clamp(0.001, 0.05);
        self.spawn_cooldown -= dt;
        if self.spawn_cooldown <= 0.0 {
            if self.r_count < 8 && self.s_count < 320 {
                if self.side_toggle % 3 == 0 {
                    let cl = self.rng.next_usize(PALETTE_LEN);
                    let cr = (cl + 1 + self.rng.next_usize(PALETTE_LEN - 1)) % PALETTE_LEN;
                    self.spawn_rocket(false, w, h, cl as u8);
                    self.spawn_rocket(true, w, h, cr as u8);
                } else {
                    let right = (self.side_toggle % 2) == 1;
                    let col = self.rng.next_usize(PALETTE_LEN) as u8;
                    self.spawn_rocket(right, w, h, col);
                }
                self.side_toggle = self.side_toggle.wrapping_add(1);
            }
            self.spawn_cooldown = 0.58 + self.rng.next_f64() * 0.42;
        }

        // Update rockets (swap-remove dead rockets cleanly in O(1) without heap churn)
        let mut i = self.r_count;
        while i > 0 {
            i -= 1;
            let tc = (self.r_trail_count[i] as usize).min(TRAIL_LEN);
            for t in (1..TRAIL_LEN).rev() {
                self.r_trail_x[i][t] = self.r_trail_x[i][t - 1];
                self.r_trail_y[i][t] = self.r_trail_y[i][t - 1];
            }
            self.r_trail_x[i][0] = self.r_x[i];
            self.r_trail_y[i][0] = self.r_y[i];
            if tc < TRAIL_LEN {
                self.r_trail_count[i] = (tc + 1) as u8;
            }

            self.r_x[i] += self.r_vx[i] * dt;
            self.r_y[i] += self.r_vy[i] * dt;
            self.r_vy[i] += 235.0 * dt;

            if self.r_y[i] <= self.r_target_y[i] || self.r_vy[i] >= -35.0 {
                let rx = self.r_x[i];
                let ry = self.r_y[i];
                let rc = self.r_color[i];
                self.r_count -= 1;
                let last = self.r_count;
                if i != last {
                    self.r_x[i] = self.r_x[last];
                    self.r_y[i] = self.r_y[last];
                    self.r_vx[i] = self.r_vx[last];
                    self.r_vy[i] = self.r_vy[last];
                    self.r_target_y[i] = self.r_target_y[last];
                    self.r_color[i] = self.r_color[last];
                    self.r_trail_count[i] = self.r_trail_count[last];
                    self.r_trail_x[i] = self.r_trail_x[last];
                    self.r_trail_y[i] = self.r_trail_y[last];
                }
                self.explode_rocket(rx, ry, rc);
            }
        }

        // SoA tight vectorizable spark integration + O(1) swap-remove compaction
        let drag = 0.976_f64.powf(dt * 60.0);
        let grav_dt = 140.0 * dt;
        let mut s = 0usize;
        while s < self.s_count {
            let x = self.s_x[s];
            let y = self.s_y[s];
            self.s_prev_x[s] = x;
            self.s_prev_y[s] = y;
            let vx = self.s_vx[s] * drag;
            let vy = self.s_vy[s] * drag + grav_dt;
            self.s_vx[s] = vx;
            self.s_vy[s] = vy;
            self.s_x[s] = x + vx * dt;
            self.s_y[s] = y + vy * dt;
            let life = self.s_life[s] - dt;
            self.s_life[s] = life;

            if life <= 0.0 {
                self.s_count -= 1;
                let last = self.s_count;
                if s != last {
                    self.s_x[s] = self.s_x[last];
                    self.s_y[s] = self.s_y[last];
                    self.s_prev_x[s] = self.s_prev_x[last];
                    self.s_prev_y[s] = self.s_prev_y[last];
                    self.s_vx[s] = self.s_vx[last];
                    self.s_vy[s] = self.s_vy[last];
                    self.s_life[s] = self.s_life[last];
                    self.s_max_life[s] = self.s_max_life[last];
                    self.s_size[s] = self.s_size[last];
                    self.s_color[s] = self.s_color[last];
                    self.s_twinkle[s] = self.s_twinkle[last];
                }
            } else {
                s += 1;
            }
        }
    }

    pub fn pack_output(
        &self,
        rockets_out: &mut [f64],
        max_rockets: usize,
        sparks_out: &mut [f64],
        max_sparks: usize,
    ) -> (usize, usize) {
        let rc = self.r_count.min(max_rockets);
        for i in 0..rc {
            let b = i * ROCKET_OUT_STRIDE;
            rockets_out[b] = self.r_x[i];
            rockets_out[b + 1] = self.r_y[i];
            rockets_out[b + 2] = self.r_color[i] as f64;
            rockets_out[b + 3] = self.r_trail_count[i] as f64;
            for t in 0..TRAIL_LEN {
                rockets_out[b + 4 + t] = self.r_trail_x[i][t];
                rockets_out[b + 14 + t] = self.r_trail_y[i][t];
            }
        }

        let sc = self.s_count.min(max_sparks);
        for i in 0..sc {
            let b = i * SPARK_OUT_STRIDE;
            sparks_out[b] = self.s_x[i];
            sparks_out[b + 1] = self.s_y[i];
            sparks_out[b + 2] = self.s_prev_x[i];
            sparks_out[b + 3] = self.s_prev_y[i];
            sparks_out[b + 4] = self.s_life[i];
            sparks_out[b + 5] = self.s_max_life[i];
            sparks_out[b + 6] = self.s_size[i];
            sparks_out[b + 7] = self.s_color[i] as f64;
            sparks_out[b + 8] = self.s_twinkle[i] as f64;
        }

        (rc, sc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fireworks_soa_prewarm_and_step() {
        let mut eng = FireworksEngine::new(20270101);
        eng.prewarm(1120.0, 680.0);
        let mut rbuf = [0.0f64; MAX_ROCKETS * ROCKET_OUT_STRIDE];
        let mut sbuf = [0.0f64; MAX_SPARKS * SPARK_OUT_STRIDE];
        let (rc, sc) = eng.pack_output(&mut rbuf, MAX_ROCKETS, &mut sbuf, MAX_SPARKS);
        assert!(rc > 0);
        assert!(sc > 40);
        for _ in 0..30 {
            eng.step(1.0 / 60.0, 1120.0, 680.0);
        }
    }
}
