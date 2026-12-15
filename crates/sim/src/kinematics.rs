use crate::{MissileEntity, TrackEntity};
use air_command_data::WeaponDef;

#[inline]
pub fn dist_sq(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}

#[inline]
pub fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    dist_sq(a, b).sqrt()
}

pub fn normalize_or_zero(v: [f32; 2]) -> [f32; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len]
    } else {
        [0.0, 0.0]
    }
}

/// Advances an airborne or ground-moving track along its waypoints or heading.
pub fn step_track(track: &mut TrackEntity, dt_s: f32) {
    if !track.alive {
        return;
    }
    track.prev_pos = track.pos;

    if let Some(wp) = track.waypoints.get(track.waypoint_idx).copied() {
        let to_wp = [wp[0] - track.pos[0], wp[1] - track.pos[1]];
        let d = (to_wp[0] * to_wp[0] + to_wp[1] * to_wp[1]).sqrt();
        let step_dist = track.speed_km_s * dt_s;
        if d <= step_dist.max(0.8) {
            track.pos = wp;
            track.waypoint_idx += 1;
        } else {
            let dir = [to_wp[0] / d, to_wp[1] / d];
            track.vel = [dir[0] * track.speed_km_s, dir[1] * track.speed_km_s];
            track.pos[0] += track.vel[0] * dt_s;
            track.pos[1] += track.vel[1] * dt_s;
        }
    } else {
        track.pos[0] += track.vel[0] * dt_s;
        track.pos[1] += track.vel[1] * dt_s;
    }
}

/// Proportional Navigation (PN) missile guidance with boost/sustain/coast energy profile.
/// Returns `Some(closest_approach_km)` if missile reached intercept proximity or burned out.
pub fn step_missile_pn(
    missile: &mut MissileEntity,
    weapon: &WeaponDef,
    target_pos: Option<[f32; 2]>,
    target_vel: Option<[f32; 2]>,
    dt_s: f32,
) -> Option<f32> {
    missile.prev_pos = missile.pos;
    missile.flight_time_s += dt_s;

    // Energy decay after motor burnout (coast drag)
    let speed = if missile.flight_time_s <= weapon.burn_time_s {
        weapon.speed_km_s
    } else {
        let coast_s = missile.flight_time_s - weapon.burn_time_s;
        (weapon.speed_km_s * (-0.025 * coast_s).exp()).max(weapon.speed_km_s * 0.32)
    };

    if let Some(t_pos) = target_pos {
        let t_vel = target_vel.unwrap_or([0.0, 0.0]);
        let rx = t_pos[0] - missile.pos[0];
        let ry = t_pos[1] - missile.pos[1];
        let r2 = rx * rx + ry * ry;
        let r = r2.sqrt();

        // Check proximity fuse before moving past target
        let step_dist = speed * dt_s;
        let intercept_radius_km = step_dist.max(0.45);
        if r <= intercept_radius_km {
            missile.pos = t_pos;
            return Some(r);
        }

        // Line-of-sight angular rate lambda_dot = (r x v_rel) / |r|^2
        let vrx = t_vel[0] - missile.vel[0];
        let vry = t_vel[1] - missile.vel[1];
        let lambda_dot = (rx * vry - ry * vrx) / r2.max(0.01);

        // Closing velocity V_c = -(r . v_rel) / |r|
        let v_c = (-(rx * vrx + ry * vry) / r.max(0.01)).max(speed * 0.4);

        // Lateral acceleration perpendicular to missile velocity
        let cur_dir = normalize_or_zero(missile.vel);
        let perp = [-cur_dir[1], cur_dir[0]];
        let a_n = weapon.pn_gain * v_c * lambda_dot;
        let max_turn_accel = speed * 2.2;
        let clamped_a = a_n.clamp(-max_turn_accel, max_turn_accel);

        let next_vx = cur_dir[0] * speed + perp[0] * clamped_a * dt_s;
        let next_vy = cur_dir[1] * speed + perp[1] * clamped_a * dt_s;
        let new_dir = normalize_or_zero([next_vx, next_vy]);
        missile.vel = [new_dir[0] * speed, new_dir[1] * speed];
    } else {
        let dir = normalize_or_zero(missile.vel);
        missile.vel = [dir[0] * speed, dir[1] * speed];
    }

    missile.pos[0] += missile.vel[0] * dt_s;
    missile.pos[1] += missile.vel[1] * dt_s;

    if let Some(t_pos) = target_pos {
        let r_after = dist(missile.pos, t_pos);
        let intercept_radius_km = (speed * dt_s).max(0.45);
        if r_after <= intercept_radius_km {
            return Some(r_after);
        }
    }

    None
}
