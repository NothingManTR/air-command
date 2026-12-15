mod hud;
mod map_render;
mod nato_render;

use air_command_data::{load_game_data, GameData};
use air_command_sim::{EntityId, SimCommand, SimEngine, SimEvent, FIXED_DT_S};
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy_egui::EguiPlugin;
use std::path::PathBuf;

#[derive(Resource)]
pub struct GameSimResource {
    pub initial_data: GameData,
    pub engine: SimEngine,
    pub accumulator_s: f32,
}

impl GameSimResource {
    pub fn reset(&mut self) {
        self.engine = SimEngine::new(self.initial_data.clone(), 42);
        self.accumulator_s = 0.0;
    }
}

#[derive(Resource)]
pub struct SimSpeedState {
    pub paused: bool,
    pub multiplier: f32,
}

impl Default for SimSpeedState {
    fn default() -> Self {
        Self {
            paused: false,
            multiplier: 1.0,
        }
    }
}

#[derive(Resource, Default)]
pub struct SelectionState {
    pub selected_unit: Option<EntityId>,
    pub selected_track: Option<EntityId>,
    pub hovered_track: Option<EntityId>,
}

#[derive(Resource)]
pub struct OverlayToggles {
    pub show_composite_iads: bool,
    pub show_borders_and_airways: bool,
}

impl Default for OverlayToggles {
    fn default() -> Self {
        Self {
            show_composite_iads: false,
            show_borders_and_airways: true,
        }
    }
}

pub struct TickerEntry {
    pub time_s: f32,
    pub text: String,
    pub focus_pos: Option<[f32; 2]>,
}

#[derive(Resource, Default)]
pub struct EventTickerLog {
    pub entries: Vec<TickerEntry>,
}

fn find_assets_root() -> PathBuf {
    let candidates = [
        PathBuf::from("assets"),
        PathBuf::from("../../assets"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("data/units.json").exists())
        .expect("Could not locate assets/data/units.json")
}

fn main() {
    let assets_root = find_assets_root();
    let data = load_game_data(&assets_root, "scenarios/m1_baltic_watch.json")
        .expect("Failed to load Baltic Watch scenario");
    let engine = SimEngine::new(data.clone(), 42);
    let initial_unit = engine.world.units.first().map(|u| u.id);

    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Air Command: Baltic Shield".to_string(),
                resolution: (1440.0_f32, 900.0_f32).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin)
        .insert_resource(ClearColor(Color::srgb(0.03, 0.06, 0.10)))
        .insert_resource(GameSimResource {
            initial_data: data,
            engine,
            accumulator_s: 0.0,
        })
        .insert_resource(SimSpeedState::default())
        .insert_resource(SelectionState {
            selected_unit: initial_unit,
            selected_track: None,
            hovered_track: None,
        })
        .insert_resource(OverlayToggles::default())
        .insert_resource(EventTickerLog::default())
        .add_systems(Startup, (setup_camera, map_render::spawn_dem_map_sprite))
        .add_systems(
            Update,
            (
                handle_camera_and_time_controls,
                handle_map_picking,
                step_simulation,
                map_render::draw_theater_vectors,
                nato_render::draw_nato_tactical_layer,
                nato_render::sync_nato_labels,
                hud::draw_tactical_hud,
            )
                .chain(),
        )
        .run();
}

fn setup_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Transform::from_xyz(260.0, 230.0, 100.0),
        OrthographicProjection {
            scale: 0.55,
            ..OrthographicProjection::default_2d()
        },
    ));
}

fn handle_camera_and_time_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: EventReader<MouseWheel>,
    mut motion: EventReader<bevy::input::mouse::MouseMotion>,
    time: Res<Time>,
    mut speed: ResMut<SimSpeedState>,
    mut q_cam: Query<(&mut Transform, &mut OrthographicProjection), With<Camera2d>>,
) {
    if keys.just_pressed(KeyCode::Space) {
        speed.paused = !speed.paused;
    }
    if keys.just_pressed(KeyCode::Digit1) {
        speed.paused = false;
        speed.multiplier = 1.0;
    }
    if keys.just_pressed(KeyCode::Digit2) {
        speed.paused = false;
        speed.multiplier = 2.0;
    }
    if keys.just_pressed(KeyCode::Digit3) {
        speed.paused = false;
        speed.multiplier = 5.0;
    }
    if keys.just_pressed(KeyCode::Digit4) {
        speed.paused = false;
        speed.multiplier = 10.0;
    }

    let Ok((mut tf, mut proj)) = q_cam.get_single_mut() else {
        return;
    };

    let pan_speed = 220.0 * proj.scale * time.delta_secs();
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        tf.translation.y += pan_speed;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        tf.translation.y -= pan_speed;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        tf.translation.x -= pan_speed;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        tf.translation.x += pan_speed;
    }

    if mouse.pressed(MouseButton::Middle) {
        for ev in motion.read() {
            tf.translation.x -= ev.delta.x * proj.scale;
            tf.translation.y += ev.delta.y * proj.scale;
        }
    } else {
        motion.clear();
    }

    for ev in wheel.read() {
        let factor = if ev.y > 0.0 { 0.88 } else { 1.14 };
        proj.scale = (proj.scale * factor).clamp(0.12, 1.5);
    }
}

fn handle_map_picking(
    mouse: Res<ButtonInput<MouseButton>>,
    q_win: Query<&Window>,
    q_cam: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut contexts: bevy_egui::EguiContexts,
    mut sim_res: ResMut<GameSimResource>,
    mut selection: ResMut<SelectionState>,
) {
    let egui_wants_pointer = contexts
        .try_ctx_mut()
        .map(|ctx| ctx.is_pointer_over_area() || ctx.is_using_pointer())
        .unwrap_or(false);
    if egui_wants_pointer {
        selection.hovered_track = None;
        return;
    }

    let Ok(win) = q_win.get_single() else {
        return;
    };
    let Some(cursor) = win.cursor_position() else {
        return;
    };
    let Ok((cam, cam_tf)) = q_cam.get_single() else {
        return;
    };
    let Ok(world_pos) = cam.viewport_to_world_2d(cam_tf, cursor) else {
        return;
    };

    // Track hover detection for Pk / Firing-Block badge
    selection.hovered_track = sim_res
        .engine
        .world
        .tracks
        .iter()
        .filter(|t| t.alive && t.detected_by_player)
        .min_by(|a, b| {
            let da = Vec2::new(a.pos[0], a.pos[1]).distance_squared(world_pos);
            let db = Vec2::new(b.pos[0], b.pos[1]).distance_squared(world_pos);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .filter(|t| Vec2::new(t.pos[0], t.pos[1]).distance(world_pos) <= 12.0)
        .map(|t| t.id);

    if mouse.just_pressed(MouseButton::Left) {
        let clicked_unit = sim_res
            .engine
            .world
            .units
            .iter()
            .filter(|u| u.alive)
            .min_by(|a, b| {
                let da = Vec2::new(a.pos[0], a.pos[1]).distance_squared(world_pos);
                let db = Vec2::new(b.pos[0], b.pos[1]).distance_squared(world_pos);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .filter(|u| Vec2::new(u.pos[0], u.pos[1]).distance(world_pos) <= 14.0)
            .map(|u| u.id);

        if let Some(uid) = clicked_unit {
            selection.selected_unit = Some(uid);
        } else if let Some(tid) = selection.hovered_track {
            selection.selected_track = Some(tid);
        }
    }

    if mouse.just_pressed(MouseButton::Right) {
        if let Some(uid) = selection.selected_unit {
            sim_res.engine.queue_command(SimCommand::RelocateUnit {
                unit_id: uid,
                dest: [world_pos.x, world_pos.y],
            });
        }
    }
}

fn step_simulation(
    time: Res<Time>,
    mut sim_res: ResMut<GameSimResource>,
    mut speed: ResMut<SimSpeedState>,
    mut ticker: ResMut<EventTickerLog>,
) {
    if speed.paused || sim_res.engine.world.mission_finished {
        return;
    }

    sim_res.accumulator_s += time.delta_secs() * speed.multiplier;
    let max_ticks_per_frame = 15;
    let mut ticks = 0;

    while sim_res.accumulator_s >= FIXED_DT_S && ticks < max_ticks_per_frame {
        sim_res.accumulator_s -= FIXED_DT_S;
        ticks += 1;
        let sim_t = sim_res.engine.world.sim_time_s;
        let events = sim_res.engine.step();
        for ev in events {
            match ev {
                SimEvent::WaveStarted { wave_name, .. } => {
                    ticker.entries.push(TickerEntry {
                        time_s: sim_t,
                        text: format!("NEW RAID: {}", wave_name),
                        focus_pos: None,
                    });
                    if speed.multiplier > 2.0 {
                        speed.multiplier = 1.0;
                    }
                }
                SimEvent::ArmInbound { target_callsign, .. } => {
                    ticker.entries.push(TickerEntry {
                        time_s: sim_t,
                        text: format!("WARNING: ARM inbound on {}!", target_callsign),
                        focus_pos: None,
                    });
                    speed.multiplier = 1.0;
                }
                SimEvent::EscalationTierShift { new_tier, tier_name, .. } => {
                    ticker.entries.push(TickerEntry {
                        time_s: sim_t,
                        text: format!("ESCALATION -> Tier {}: {}", new_tier, tier_name),
                        focus_pos: None,
                    });
                }
                SimEvent::PoliticalSanction { reason } => {
                    ticker.entries.push(TickerEntry {
                        time_s: sim_t,
                        text: format!("SANCTION: {}", reason),
                        focus_pos: None,
                    });
                }
                SimEvent::HvaDamaged { hva_name, remaining_hp, .. } => {
                    ticker.entries.push(TickerEntry {
                        time_s: sim_t,
                        text: format!("HIT: {} ({:.0}% HP left)", hva_name, remaining_hp),
                        focus_pos: None,
                    });
                }
                SimEvent::InterceptResult { hit, target_callsign, .. } => {
                    ticker.entries.push(TickerEntry {
                        time_s: sim_t,
                        text: format!(
                            "{}: {}",
                            if hit { "SPLASH" } else { "MISS" },
                            target_callsign
                        ),
                        focus_pos: None,
                    });
                }
                _ => {}
            }
        }
    }
}
