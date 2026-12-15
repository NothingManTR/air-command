use crate::{GameSimResource, OverlayToggles, SelectionState};
use air_command_data::{Faction, NatoSymbolKind};
use air_command_sim::{EntityId, TrackIdentification};
use bevy::prelude::*;
use std::collections::HashMap;

#[derive(Component)]
pub struct UnitLabelTag {
    pub entity_id: EntityId,
    pub is_track: bool,
}

/// Draws MIL-STD-2525D NATO tactical symbology, anti-ring-spaghetti sensor/WEZ rings, and missile arcs.
pub fn draw_nato_tactical_layer(
    mut gizmos: Gizmos,
    sim_res: Res<GameSimResource>,
    selection: Res<SelectionState>,
    overlays: Res<OverlayToggles>,
    time: Res<Time>,
) {
    let world = &sim_res.engine.world;
    let data = &sim_res.engine.data;

    // 1. Friendly player units (Blue MIL-STD-2525D rectangles)
    for unit in &world.units {
        if !unit.alive {
            continue;
        }
        let p = Vec2::new(unit.pos[0], unit.pos[1]);
        let is_selected = selection.selected_unit == Some(unit.id);
        let frame_col = if is_selected {
            Color::srgb(0.45, 0.95, 1.0)
        } else {
            Color::srgb(0.22, 0.66, 1.0)
        };

        // Friendly NATO rectangle frame
        let size = if is_selected {
            Vec2::new(9.5, 6.8)
        } else {
            Vec2::new(8.0, 5.6)
        };
        gizmos.rect_2d(Isometry2d::from_translation(p), size, frame_col);

        // Interior NATO role glyph
        if let Some(def) = data.units.get(&unit.unit_id) {
            match def.nato_symbol {
                NatoSymbolKind::AirDefenseLongRange | NatoSymbolKind::AirDefenseShortRange => {
                    // Air defense dome arc / chevron inside frame
                    gizmos.line_2d(p + Vec2::new(-2.8, -1.5), p + Vec2::new(0.0, 1.8), frame_col);
                    gizmos.line_2d(p + Vec2::new(0.0, 1.8), p + Vec2::new(2.8, -1.5), frame_col);
                }
                NatoSymbolKind::RadarStation => {
                    // Radar dish / wave inside frame
                    gizmos.circle_2d(Isometry2d::from_translation(p), 1.8, frame_col);
                }
                _ => {}
            }

            // Anti-ring-spaghetti: show detailed sensor/WEZ rings ONLY for selected unit,
            // plus optional composite IADS boundary when toggled on.
            if is_selected {
                if let Some(sid) = &def.sensor_id {
                    if let Some(sdef) = data.sensors.get(sid) {
                        let r_col = if unit.currently_emitting {
                            Color::srgba(0.20, 0.85, 0.95, 0.55)
                        } else {
                            Color::srgba(0.40, 0.50, 0.60, 0.25)
                        };
                        gizmos.circle_2d(Isometry2d::from_translation(p), sdef.max_range_km, r_col);
                    }
                }
                if let Some(wid) = &def.weapon_id {
                    if let Some(wdef) = data.weapons.get(wid) {
                        gizmos.circle_2d(
                            Isometry2d::from_translation(p),
                            wdef.max_range_km,
                            Color::srgba(0.95, 0.35, 0.30, 0.65),
                        );
                        gizmos.circle_2d(
                            Isometry2d::from_translation(p),
                            wdef.min_range_km,
                            Color::srgba(0.95, 0.35, 0.30, 0.35),
                        );
                    }
                }
            } else if overlays.show_composite_iads {
                if let Some(sid) = &def.sensor_id {
                    if let Some(sdef) = data.sensors.get(sid) {
                        if unit.currently_emitting {
                            gizmos.circle_2d(
                                Isometry2d::from_translation(p),
                                sdef.max_range_km,
                                Color::srgba(0.18, 0.72, 0.88, 0.14),
                            );
                        }
                    }
                }
            }
        }

        // Animated radar sweep line when emitting
        if unit.currently_emitting {
            let sweep_r = data
                .units
                .get(&unit.unit_id)
                .and_then(|d| d.sensor_id.as_ref())
                .and_then(|sid| data.sensors.get(sid))
                .map(|s| s.max_range_km)
                .unwrap_or(40.0);
            let angle = time.elapsed_secs() * 1.4 + (unit.id as f32) * 1.1;
            let tip = p + Vec2::new(angle.cos(), angle.sin()) * sweep_r.min(90.0);
            gizmos.line_2d(p, tip, Color::srgba(0.25, 0.90, 1.0, 0.22));
        }

        // Move destination line if relocating
        if let Some(dest) = unit.move_target {
            gizmos.line_2d(
                p,
                Vec2::new(dest[0], dest[1]),
                Color::srgba(0.45, 0.95, 1.0, 0.55),
            );
        }
    }

    // 2. Airborne tracks (only detected tracks are drawn — true Fog of War!)
    for track in &world.tracks {
        if !track.alive || !track.detected_by_player {
            continue;
        }
        let p = Vec2::new(track.pos[0], track.pos[1]);
        let is_selected = selection.selected_track == Some(track.id);

        let col = match track.identification {
            TrackIdentification::ConfirmedHostile => Color::srgb(0.98, 0.26, 0.26),
            TrackIdentification::ConfirmedCivilian => Color::srgb(0.24, 0.88, 0.48),
            TrackIdentification::Suspect => Color::srgb(0.98, 0.65, 0.15),
            TrackIdentification::Unknown => Color::srgb(0.95, 0.88, 0.25),
        };

        let r = if is_selected { 5.8 } else { 4.4 };
        match track.identification {
            TrackIdentification::ConfirmedHostile => {
                // NATO Hostile Diamond
                let top = p + Vec2::new(0.0, r);
                let right = p + Vec2::new(r, 0.0);
                let bot = p + Vec2::new(0.0, -r);
                let left = p + Vec2::new(-r, 0.0);
                gizmos.line_2d(top, right, col);
                gizmos.line_2d(right, bot, col);
                gizmos.line_2d(bot, left, col);
                gizmos.line_2d(left, top, col);
            }
            TrackIdentification::ConfirmedCivilian => {
                // NATO Neutral/Civilian Square
                gizmos.rect_2d(Isometry2d::from_translation(p), Vec2::splat(r * 1.65), col);
            }
            TrackIdentification::Unknown | TrackIdentification::Suspect => {
                // NATO Unknown Quatrefoil-style rounded cross / circle + brackets
                gizmos.circle_2d(Isometry2d::from_translation(p), r, col);
                gizmos.rect_2d(
                    Isometry2d::from_translation(p),
                    Vec2::splat(r * 1.45),
                    col.with_alpha(0.55),
                );
            }
        }

        // Velocity leader vector
        let vel_vec = Vec2::new(track.vel[0], track.vel[1]);
        if vel_vec.length_squared() > 1e-5 {
            gizmos.line_2d(p, p + vel_vec.normalize() * 9.0, col.with_alpha(0.8));
        }

        if is_selected {
            gizmos.circle_2d(
                Isometry2d::from_translation(p),
                8.2,
                Color::srgba(1.0, 1.0, 1.0, 0.85),
            );
        }
    }

    // 3. Active Missiles & Intercept Vectors
    for m in &world.missiles {
        if !m.alive {
            continue;
        }
        let p = Vec2::new(m.pos[0], m.pos[1]);
        let col = if m.faction == Faction::Friendly {
            Color::srgb(0.35, 0.95, 1.0)
        } else {
            Color::srgb(1.0, 0.30, 0.15)
        };
        let vel = Vec2::new(m.vel[0], m.vel[1]);
        let dir = if vel.length_squared() > 1e-6 {
            vel.normalize()
        } else {
            Vec2::Y
        };
        gizmos.line_2d(p - dir * 5.0, p + dir * 2.0, col);
        gizmos.circle_2d(Isometry2d::from_translation(p), 1.6, col);

        // Faint guidance line to target
        if let Some(tid) = m.target_track_id {
            if let Some(tr) = world.tracks.iter().find(|t| t.id == tid && t.alive) {
                gizmos.line_2d(
                    p,
                    Vec2::new(tr.pos[0], tr.pos[1]),
                    col.with_alpha(0.28),
                );
            }
        } else if let Some(pid) = m.target_player_id {
            if let Some(u) = world.units.iter().find(|u| u.id == pid && u.alive) {
                gizmos.line_2d(
                    p,
                    Vec2::new(u.pos[0], u.pos[1]),
                    Color::srgba(1.0, 0.25, 0.25, 0.45),
                );
            }
        }
    }
}

/// Keeps compact 2D text labels synced with units & detected tracks.
pub fn sync_nato_labels(
    mut commands: Commands,
    sim_res: Res<GameSimResource>,
    mut q_labels: Query<(Entity, &UnitLabelTag, &mut Transform, &mut Text2d, &mut TextColor)>,
) {
    let world = &sim_res.engine.world;
    let mut existing_units: HashMap<EntityId, Entity> = HashMap::new();
    let mut existing_tracks: HashMap<EntityId, Entity> = HashMap::new();

    for (e, tag, mut tf, mut txt, mut col) in &mut q_labels {
        if tag.is_track {
            if let Some(tr) = world
                .tracks
                .iter()
                .find(|t| t.id == tag.entity_id && t.alive && t.detected_by_player)
            {
                existing_tracks.insert(tr.id, e);
                tf.translation = Vec3::new(tr.pos[0] + 6.5, tr.pos[1] - 4.0, 5.0);
                let spd_kts = (tr.speed_km_s * 1943.84) as u32;
                let tag_str = match tr.identification {
                    TrackIdentification::Unknown => format!("? {} [{}]", tr.callsign, tr.alt_band.short_tag()),
                    TrackIdentification::Suspect => format!("SUSP {} [{}]", tr.callsign, tr.alt_band.short_tag()),
                    TrackIdentification::ConfirmedCivilian => format!("CIV {} [{}]", tr.callsign, tr.alt_band.short_tag()),
                    TrackIdentification::ConfirmedHostile => format!("{} [{} {}kt]", tr.callsign, tr.alt_band.short_tag(), spd_kts),
                };
                txt.0 = tag_str;
                col.0 = match tr.identification {
                    TrackIdentification::ConfirmedHostile => Color::srgb(1.0, 0.45, 0.45),
                    TrackIdentification::ConfirmedCivilian => Color::srgb(0.45, 0.95, 0.60),
                    TrackIdentification::Suspect => Color::srgb(1.0, 0.72, 0.30),
                    TrackIdentification::Unknown => Color::srgb(0.95, 0.90, 0.40),
                };
            } else {
                commands.entity(e).despawn();
            }
        } else if let Some(u) = world.units.iter().find(|u| u.id == tag.entity_id && u.alive) {
            existing_units.insert(u.id, e);
            tf.translation = Vec3::new(u.pos[0] + 6.5, u.pos[1] + 4.5, 5.0);
            let em_tag = if u.currently_emitting { "RADAR ON" } else { "DARK" };
            txt.0 = format!("{} [{}]", u.callsign, em_tag);
            col.0 = Color::srgb(0.55, 0.85, 1.0);
        } else {
            commands.entity(e).despawn();
        }
    }

    for u in &world.units {
        if u.alive && !existing_units.contains_key(&u.id) {
            commands.spawn((
                UnitLabelTag {
                    entity_id: u.id,
                    is_track: false,
                },
                Text2d::new(u.callsign.clone()),
                TextFont {
                    font_size: 11.0,
                    ..default()
                },
                TextColor(Color::srgb(0.55, 0.85, 1.0)),
                Transform::from_xyz(u.pos[0] + 6.5, u.pos[1] + 4.5, 5.0),
            ));
        }
    }

    for tr in &world.tracks {
        if tr.alive && tr.detected_by_player && !existing_tracks.contains_key(&tr.id) {
            commands.spawn((
                UnitLabelTag {
                    entity_id: tr.id,
                    is_track: true,
                },
                Text2d::new(tr.callsign.clone()),
                TextFont {
                    font_size: 11.0,
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.90, 0.40)),
                Transform::from_xyz(tr.pos[0] + 6.5, tr.pos[1] - 4.0, 5.0),
            ));
        }
    }
}
