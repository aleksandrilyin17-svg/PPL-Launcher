/// Real-time 19-spring second-order damper physics + articulated skeleton kinematics.
/// Framerate-independent (real wall-clock dt) with zero allocations per frame.
/// Flat f64 slice ABI for 100% blittable zero-copy P/Invoke from .NET Framework.

use std::f64::consts::PI;

/// State layout (44 f64):
///   [0] anim_phase
///   [1] yaw_angle
///   [2] prev_yaw_angle
///   [3] target_yaw
///   [4] prev_head_yaw
///   [5] prev_head_pitch
///   [6..44] 19 springs as (pos, vel) pairs:
///     0: spin_lag, 1: spin_flare, 2: head_lag_x, 3: head_lag_z,
///     4: tail1, 5: tail2, 6: pom, 7: lantern_x, 8: lantern_z,
///     9: chain1, 10: chain2, 11: chain3, 12: wing_inner, 13: wing_outer,
///     14: scarf, 15: ear_l, 16: ear_r, 17: antenna, 18: aura_lag
pub const PHYSICS_STATE_LEN: usize = 44;

/// Output layout (77 f64):
///   0: yaw_angle, 1: player_bob_y, 2: torso_pitch, 3: torso_yaw,
///   4: head_pitch, 5: head_yaw, 6: head_roll,
///   7: left_arm_pitch, 8: right_arm_pitch, 9: left_arm_roll, 10: right_arm_roll,
///   11: left_leg_pitch, 12: right_leg_pitch,
///   13..19: cape_pitch[6], 19..25: cape_roll[6],
///   25: left_inner_ry, 26: left_inner_rz, 27: right_inner_ry, 28: right_inner_rz,
///   29: left_outer_ry, 30: left_outer_rz, 31: right_outer_ry, 32: right_outer_rz,
///   33: tail1_rx, 34: tail1_rz, 35: tail2_rx, 36: tail2_rz, 37: pom_rx, 38: pom_rz,
///   39: ear_l_rx, 40: ear_l_rz, 41: ear_r_rx, 42: ear_r_rz,
///   43: flap_l_rx, 44: flap_l_rz, 45: flap_r_rx, 46: flap_r_rz,
///   47: sway_l_rx, 48: sway_l_rz, 49: sway_r_rx, 50: sway_r_rz,
///   51: chain1_rx, 52: chain1_rz, 53: chain2_rx, 54: chain2_rz, 55: chain3_rx, 56: chain3_rz,
///   57: antenna_rx, 58: antenna_rz,
///   59: lantern_rx, 60: lantern_rz, 61: tassel_rx, 62: tassel_rz,
///   63: mini_head_rx, 64: mini_head_ry, 65: mini_head_rz,
///   66: scarf_rx, 67: scarf_rz,
///   68: mini_leg_l_rx, 69: mini_leg_r_rx, 70: mini_arm_l_rx, 71: mini_arm_r_rx,
///   72: halo_ring_ry, 73: halo_ring_ty, 74: halo_orbit_ry, 75: halo_orbit_ty,
///   76: crys_l_ry, 77: crys_l_ty, 78: crys_r_ry, 79: crys_r_ty,
///   80: aura_orbit_ry, 81: aura_bob_y
pub const PHYSICS_OUT_LEN: usize = 82;

#[inline(always)]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline(always)]
fn step_spring(state: &mut [f64], slot: usize, target: f64, stiffness: f64, damping: f64, dt: f64) -> f64 {
    let idx = 6 + slot * 2;
    let mut pos = state[idx];
    let mut vel = state[idx + 1];
    let steps = if dt > 0.022 { 2 } else { 1 };
    let h = dt / (steps as f64);
    for _ in 0..steps {
        let force = (target - pos) * stiffness - vel * damping;
        vel += force * h;
        pos += vel * h;
        if pos > 85.0 {
            pos = 85.0;
            if vel > 0.0 {
                vel = 0.0;
            }
        } else if pos < -85.0 {
            pos = -85.0;
            if vel < 0.0 {
                vel = 0.0;
            }
        }
    }
    state[idx] = pos;
    state[idx + 1] = vel;
    pos
}

pub fn step_physics_slice(state: &mut [f64], raw_dt: f64, is_dragging: bool, out: &mut [f64]) -> i32 {
    if state.len() < PHYSICS_STATE_LEN || out.len() < PHYSICS_OUT_LEN {
        return -2;
    }

    let dt = clamp(raw_dt, 0.004, 0.05);
    state[0] += 2.1 * dt;
    let phase = state[0];

    let mut yaw_angle = state[1];
    let target_yaw = state[3];
    if !is_dragging {
        let diff = target_yaw - yaw_angle;
        if diff.abs() > 0.2 {
            let alpha = 1.0 - (-8.72 * dt).exp();
            yaw_angle += diff * alpha;
        } else if diff.abs() > 0.001 {
            yaw_angle = target_yaw;
        }
        state[1] = yaw_angle;
    }

    let yaw_delta = yaw_angle - state[2];
    state[2] = yaw_angle;
    let yaw_vel = clamp(yaw_delta / dt, -520.0, 520.0);

    // 1. Articulated player skeleton idle kinematics
    let breath = (phase * 0.9).sin();
    let h_yaw = (phase * 0.55).sin() * 6.5;
    let h_pitch = (phase * 0.78 + 0.6).sin() * 2.6;
    let h_roll = (phase * 0.42 + 1.1).sin() * 1.8;

    let head_yaw_vel = clamp((h_yaw - state[4]) / dt, -180.0, 180.0);
    let head_pitch_vel = clamp((h_pitch - state[5]) / dt, -180.0, 180.0);
    state[4] = h_yaw;
    state[5] = h_pitch;

    out[0] = yaw_angle;
    out[1] = breath * 0.22;
    out[2] = breath * 1.1;
    out[3] = (phase * 0.45).sin() * 2.2;
    out[4] = h_pitch;
    out[5] = h_yaw;
    out[6] = h_roll;

    let arm_sway = (phase * 0.85).sin() * 2.8;
    out[7] = arm_sway;
    out[8] = -arm_sway;
    out[9] = -2.4 - breath * 1.1;
    out[10] = 2.4 + breath * 1.1;

    let leg_sway = (phase * 0.45).sin() * 1.4;
    out[11] = leg_sway;
    out[12] = -leg_sway;

    // 2. 19-Spring second-order damper simulation
    let spin_lag = step_spring(state, 0, clamp(-yaw_vel * 0.085, -36.0, 36.0), 42.0, 6.2, dt);
    let spin_flare = step_spring(state, 1, clamp(yaw_vel.abs() * 0.055, 0.0, 28.0), 34.0, 5.4, dt);
    let head_lag_x = step_spring(state, 2, clamp(-head_pitch_vel * 0.08 + breath * 1.5, -18.0, 18.0), 52.0, 6.2, dt);
    let head_lag_z = step_spring(state, 3, clamp(-head_yaw_vel * 0.06 - yaw_vel * 0.05, -24.0, 24.0), 55.0, 6.5, dt);

    // 6-segment articulated cloth cape
    for i in 0..6 {
        let fi = i as f64;
        let wave = (phase * 2.1 - fi * 0.65).sin() * (1.2 + fi * 0.72);
        let base_curve = if i == 0 { -8.0 - spin_flare * 0.55 } else { -1.6 - spin_flare * 0.14 };
        out[13 + i] = base_curve - wave;
        out[19 + i] = spin_lag * (0.14 + fi * 0.045) + (phase * 1.3 - fi * 0.5).sin() * 0.9;
    }

    // 2-stage articulated wings
    let inner_target = 14.0 + (phase * 1.6).sin() * 4.5 + spin_flare * 0.25;
    let outer_target = (phase * 1.6 - 0.75).sin() * 6.5 + spin_flare * 0.4;
    let w_inner = step_spring(state, 12, inner_target, 48.0, 6.8, dt);
    let w_outer = step_spring(state, 13, outer_target, 38.0, 5.5, dt);
    let w_in_rz = (phase * 1.6).sin() * 1.8;
    let w_out_rz = (phase * 1.6 - 0.7).sin() * 2.4;
    out[25] = w_inner + spin_lag * 0.15;
    out[26] = w_in_rz;
    out[27] = -w_inner + spin_lag * 0.15;
    out[28] = -w_in_rz;
    out[29] = w_outer;
    out[30] = w_out_rz;
    out[31] = -w_outer;
    out[32] = -w_out_rz;

    // Winter hat 3-stage soft-body tail + pom-pom
    let t1 = step_spring(state, 4, head_lag_z * 0.45 + (phase * 1.7).sin() * 2.2, 46.0, 5.2, dt);
    let t2 = step_spring(state, 5, t1 * 1.25 + head_lag_z * 0.5 + (phase * 1.7 - 0.6).sin() * 3.5, 36.0, 4.4, dt);
    let pom = step_spring(state, 6, t2 * 1.15 + (phase * 1.7 - 1.2).sin() * 4.5, 28.0, 3.6, dt);
    out[33] = head_lag_x * 0.35;
    out[34] = t1;
    out[35] = head_lag_x * 0.55;
    out[36] = t2;
    out[37] = head_lag_x * 0.7 + spin_flare * 0.35;
    out[38] = pom;

    // Cat ears independent spring droop + periodic twitch
    let twitch_phase = phase % 8.5;
    let twitch_r = if twitch_phase > 7.7 { ((twitch_phase - 7.7) * 26.0).sin() * 11.0 } else { 0.0 };
    let twitch_l = if twitch_phase > 3.6 && twitch_phase < 4.1 { ((twitch_phase - 3.6) * 28.0).sin() * 7.5 } else { 0.0 };
    let e_l = step_spring(state, 15, head_lag_z * 0.32 + twitch_l, 65.0, 5.8, dt);
    let e_r = step_spring(state, 16, head_lag_z * 0.32 - twitch_r, 65.0, 5.8, dt);
    out[39] = head_lag_x * 0.35;
    out[40] = e_l;
    out[41] = head_lag_x * 0.35;
    out[42] = e_r;

    // Pepe hat earflaps + crown tassels
    let flap_out = spin_flare * 0.45 + (phase * 1.5).sin() * 2.2;
    out[43] = head_lag_x * 0.5;
    out[44] = -flap_out + head_lag_z * 0.4;
    out[45] = head_lag_x * 0.5;
    out[46] = flap_out + head_lag_z * 0.4;

    let sway_sin = (phase * 2.0).sin() * 2.6;
    out[47] = head_lag_x * 0.65;
    out[48] = -spin_flare * 0.4 + head_lag_z * 0.55 + sway_sin;
    out[49] = head_lag_x * 0.65;
    out[50] = spin_flare * 0.4 + head_lag_z * 0.55 - sway_sin;

    // Gold monocle 3-link chain
    let c1 = step_spring(state, 9, head_lag_z * 0.48 + (phase * 1.9).sin() * 2.4, 48.0, 4.8, dt);
    let c2 = step_spring(state, 10, c1 * 1.15 + (phase * 1.9 - 0.6).sin() * 3.0, 38.0, 4.2, dt);
    let c3 = step_spring(state, 11, c2 * 1.15 + (phase * 1.9 - 1.2).sin() * 3.8, 30.0, 3.6, dt);
    out[51] = head_lag_x * 0.4;
    out[52] = c1;
    out[53] = head_lag_x * 0.55;
    out[54] = c2;
    out[55] = head_lag_x * 0.7;
    out[56] = c3;

    // Cyber visor micro-antenna
    let ant = step_spring(state, 17, head_lag_z * 0.85 + (phase * 3.2).sin() * 2.5, 72.0, 4.2, dt);
    out[57] = head_lag_x * 0.75;
    out[58] = ant;

    // Backpack lantern + sword pommel tassel
    let lan_x = step_spring(state, 7, spin_flare * 0.4 + (phase * 1.6).cos() * 2.5, 34.0, 3.8, dt);
    let lan_z = step_spring(state, 8, spin_lag * 0.75 + (phase * 2.1).sin() * 4.2, 34.0, 3.4, dt);
    out[59] = lan_x;
    out[60] = lan_z;
    out[61] = lan_x * 0.8;
    out[62] = lan_z * 1.15;

    // Mini-Pepe companion
    let scf = step_spring(state, 14, spin_lag * 0.65 + spin_flare * 0.45 + (phase * 2.4).sin() * 5.0, 40.0, 4.6, dt);
    out[63] = (phase * 1.5).sin() * 6.5;
    out[64] = (phase * 0.95).sin() * 14.0 + spin_lag * 0.25;
    out[65] = (phase * 1.2).sin() * 3.5;
    out[66] = -spin_flare * 0.4 - (phase * 2.4).sin() * 4.0;
    out[67] = scf;
    let m_leg = (phase * 2.6).sin() * 10.0;
    let m_arm = (phase * 1.8).sin() * 7.0;
    out[68] = m_leg;
    out[69] = -m_leg;
    out[70] = m_arm;
    out[71] = -m_arm;

    // Levitating Halo & Shoulder Crystals
    let halo_spin = (phase * 28.0 + spin_lag * 0.6) % 360.0;
    out[72] = halo_spin;
    out[73] = (phase * 1.8).sin() * 0.32;
    out[74] = -halo_spin * 1.35;
    out[75] = (phase * 1.8).cos() * 0.36;

    let crys_spin = (phase * 34.0 + spin_lag * 0.8) % 360.0;
    out[76] = crys_spin;
    out[77] = (phase * 2.0).sin() * 0.42;
    out[78] = -crys_spin;
    out[79] = (phase * 2.0 + PI).sin() * 0.42;

    // Orbiting spring-lagged Aura ring (19th spring!)
    let aura_lag = step_spring(state, 18, spin_lag * 0.9, 26.0, 4.2, dt);
    out[80] = (phase * 24.0 + aura_lag) % 360.0;
    out[81] = (phase * 1.4).sin() * 0.5;

    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physics_converges_framerate_independently() {
        let mut st = [0.0f64; PHYSICS_STATE_LEN];
        st[1] = -18.0;
        st[2] = -18.0;
        st[3] = 162.0;
        let mut out = [0.0f64; PHYSICS_OUT_LEN];
        for _ in 0..120 {
            assert_eq!(step_physics_slice(&mut st, 0.02, false, &mut out), 0);
            assert!(out[0].is_finite());
            assert!(out[13].is_finite());
            assert!(out[80].is_finite());
        }
        assert!((st[1] - 162.0).abs() < 0.01);
    }
}
