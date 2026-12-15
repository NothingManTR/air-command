use crate::{
    EventTickerLog, GameSimResource, OverlayToggles, SelectionState, SimSpeedState,
};
use air_command_data::{DoctrinePreset, EmconMode, RoeLevel};
use air_command_sim::combat::FireEligibility;
use air_command_sim::{SimCommand, TrackIdentification};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

#[allow(clippy::too_many_arguments)]
pub fn draw_tactical_hud(
    mut contexts: EguiContexts,
    mut sim_res: ResMut<GameSimResource>,
    mut speed: ResMut<SimSpeedState>,
    mut selection: ResMut<SelectionState>,
    mut overlays: ResMut<OverlayToggles>,
    ticker: Res<EventTickerLog>,
    mut q_cam: Query<&mut Transform, With<Camera2d>>,
) {
    let Some(ctx) = contexts.try_ctx_mut() else {
        return;
    };

    let tension = sim_res.engine.world.escalation.tension;
    let tier_def = sim_res
        .engine
        .world
        .escalation
        .current_tier_def(&sim_res.engine.data)
        .clone();
    let hva_pct = sim_res.engine.world.total_hva_integrity_pct();
    let sim_time = sim_res.engine.world.sim_time_s;
    let duration = sim_res.engine.data.scenario.duration_s;

    // 1. TOP BAR: Time, Speed, Escalation Meter, HVA Integrity, Overlay Toggles
    egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong("AIR COMMAND: BALTIC SHIELD");
            ui.separator();

            let pause_label = if speed.paused { "▶ RESUME (Space)" } else { "⏸ PAUSE (Space)" };
            if ui.button(pause_label).clicked() {
                speed.paused = !speed.paused;
            }
            for (label, mult) in [("1x", 1.0), ("2x", 2.0), ("5x", 5.0), ("10x", 10.0)] {
                let active = !speed.paused && (speed.multiplier - mult).abs() < 0.01;
                if ui.selectable_label(active, label).clicked() {
                    speed.paused = false;
                    speed.multiplier = mult;
                }
            }
            ui.label(format!("{:.0}s / {:.0}s", sim_time, duration));
            ui.separator();

            // Escalation Meter
            let esc_col = if tension >= 60 {
                egui::Color32::from_rgb(245, 75, 75)
            } else if tension >= 40 {
                egui::Color32::from_rgb(245, 175, 55)
            } else {
                egui::Color32::from_rgb(90, 210, 140)
            };
            ui.colored_label(
                esc_col,
                format!("TENSION {}/100 [T{}: {}]", tension, tier_def.level, tier_def.name),
            )
            .on_hover_text(&tier_def.description);

            ui.separator();
            ui.label(format!("HVA Integrity: {:.0}%", hva_pct));
            ui.separator();

            // Global Theater ROE
            ui.label("ROE:");
            let cur_roe = sim_res.engine.world.roe;
            for (roe, lbl, tip) in [
                (RoeLevel::HoldVidRequired, "VID REQ", "Peacetime: Only fire on confirmed hostiles inside territorial airspace."),
                (RoeLevel::WeaponsTight, "TIGHT", "Crisis: Fire only on Confirmed Hostile (Red) tracks."),
                (RoeLevel::WeaponsFree, "FREE", "War: Fire on any unverified/hostile track (High civilian risk!)."),
            ] {
                if ui.selectable_label(cur_roe == roe, lbl).on_hover_text(tip).clicked() {
                    sim_res.engine.queue_command(SimCommand::SetRoe { roe });
                }
            }

            ui.separator();
            ui.checkbox(&mut overlays.show_composite_iads, "IADS Net")
                .on_hover_text("Toggle combined radar coverage rings for all emitting units");
            ui.checkbox(&mut overlays.show_borders_and_airways, "ADIZ/Airways")
                .on_hover_text("Toggle territorial borders and commercial flight lanes");
        });
    });

    // 2. RIGHT EVENT TICKER: Clickable alerts + quick unit roster
    egui::SidePanel::right("event_ticker")
        .default_width(270.0)
        .show(ctx, |ui| {
            ui.heading("Tactical Feed");
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for entry in &ticker.entries {
                        let resp = ui.selectable_label(
                            false,
                            format!("[{:>3.0}s] {}", entry.time_s, entry.text),
                        );
                        if resp.clicked() {
                            if let Some(pos) = entry.focus_pos {
                                if let Ok(mut cam) = q_cam.get_single_mut() {
                                    cam.translation.x = pos[0];
                                    cam.translation.y = pos[1];
                                }
                            }
                        }
                    }
                });

            ui.separator();
            ui.heading("IADS Roster");
            let units_snap = sim_res.engine.world.units.clone();
            for u in units_snap {
                let status = if !u.alive {
                    "DESTROYED"
                } else if u.currently_emitting {
                    "RADAR ON"
                } else {
                    "DARK"
                };
                let selected = selection.selected_unit == Some(u.id);
                if ui
                    .selectable_label(selected, format!("{} | {} | Ammo {}/{}", u.callsign, status, u.ammo, u.max_ammo))
                    .clicked()
                {
                    selection.selected_unit = Some(u.id);
                    if let Ok(mut cam) = q_cam.get_single_mut() {
                        cam.translation.x = u.pos[0];
                        cam.translation.y = u.pos[1];
                    }
                }
            }
        });

    // 3. BOTTOM CONTEXT DOCK: Selected Unit OR Selected Track + Transparent Hover Pk/Block Badge
    egui::TopBottomPanel::bottom("context_dock").show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            if let Some(uid) = selection.selected_unit {
                if let Some(u) = sim_res.engine.world.units.iter().find(|u| u.id == uid).cloned() {
                    let plain = sim_res
                        .engine
                        .data
                        .units
                        .get(&u.unit_id)
                        .map(|d| d.plain_label.as_str())
                        .unwrap_or("");
                    ui.vertical(|ui| {
                        ui.strong(format!("{} — {}", u.callsign, plain));
                        ui.label(format!(
                            "Ammo: {}/{} | Reload: {:.1}s | Active Missiles: {}",
                            u.ammo, u.max_ammo, u.reload_timer_s, u.active_missiles
                        ));
                    });
                    ui.separator();

                    // EMCON toggle
                    ui.label("Radar (EMCON):").on_hover_text("Emission Control: Dark hides from enemy Anti-Radiation Missiles.");
                    for (mode, lbl) in [
                        (EmconMode::Active, "ACTIVE"),
                        (EmconMode::AutoBlink, "AUTO-BLINK"),
                        (EmconMode::Dark, "DARK"),
                    ] {
                        if ui.selectable_label(u.emcon == mode, lbl).clicked() {
                            sim_res.engine.queue_command(SimCommand::SetEmcon {
                                unit_id: u.id,
                                emcon: mode,
                            });
                        }
                    }

                    ui.separator();
                    // Doctrine preset
                    ui.label("Doctrine:");
                    for (doc, lbl) in [
                        (DoctrinePreset::HoldFire, "HOLD"),
                        (DoctrinePreset::ShootLookShoot, "SLS (1x)"),
                        (DoctrinePreset::Salvo2, "SALVO (2x)"),
                        (DoctrinePreset::WeaponsFree, "FREE"),
                    ] {
                        if ui.selectable_label(u.doctrine == doc, lbl).clicked() {
                            sim_res.engine.queue_command(SimCommand::SetDoctrine {
                                unit_id: u.id,
                                doctrine: doc,
                            });
                        }
                    }

                    ui.separator();
                    let mut ignore_drones = u.ignore_drones;
                    if ui
                        .checkbox(&mut ignore_drones, "Ignore Drones")
                        .on_hover_text("Save expensive Patriot missiles for cruise missiles & jets.")
                        .changed()
                    {
                        sim_res.engine.queue_command(SimCommand::SetTargetFilter {
                            unit_id: u.id,
                            ignore_drones,
                        });
                    }
                }
            } else {
                ui.label("Left-click a friendly unit or air track on the map. Right-click moves selected mobile unit.");
            }

            if let Some(tid) = selection.selected_track {
                if let Some(tr) = sim_res
                    .engine
                    .world
                    .tracks
                    .iter()
                    .find(|t| t.id == tid && t.alive && t.detected_by_player)
                    .cloned()
                {
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.strong(format!("Track: {} [{:?}]", tr.callsign, tr.identification));
                        ui.horizontal(|ui| {
                            if !tr.iff_interrogated
                                && ui
                                    .button("IFF Interrogate")
                                    .on_hover_text("Query transponder to separate Civilian airliners from Suspects.")
                                    .clicked()
                            {
                                sim_res
                                    .engine
                                    .queue_command(SimCommand::InterrogateIff { track_id: tr.id });
                            }
                            if let Some(uid) = selection.selected_unit {
                                if tr.identification != TrackIdentification::ConfirmedCivilian
                                    && ui
                                        .button("Force Fire")
                                        .on_hover_text("Manual engagement override (Warning: firing unverified/cross-border escalates tension!).")
                                        .clicked()
                                {
                                    sim_res.engine.queue_command(SimCommand::ManualEngage {
                                        unit_id: uid,
                                        track_id: tr.id,
                                    });
                                }
                            }
                        });
                    });
                }
            }
        });
    });

    // 4. HOVER CAUSALITY TOOLTIP: Transparent Pk % or explicit Firing-Block badge
    if let (Some(uid), Some(hover_tid)) = (selection.selected_unit, selection.hovered_track) {
        if let Some(tr) = sim_res
            .engine
            .world
            .tracks
            .iter()
            .find(|t| t.id == hover_tid && t.alive && t.detected_by_player)
        {
            let elig = sim_res.engine.check_fire_eligibility(uid, hover_tid);
            if let Some(cursor_pos) = ctx.input(|i| i.pointer.hover_pos()) {
                egui::Area::new(egui::Id::new("hover_pk_badge"))
                    .fixed_pos(cursor_pos + egui::vec2(16.0, 16.0))
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.strong(&tr.callsign);
                            match elig {
                                FireEligibility::CanFire(pk) => {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(90, 235, 130),
                                        format!("READY — {:.0}% Pk", pk.final_pk * 100.0),
                                    );
                                    for f in pk.factors {
                                        ui.small(format!("• {}: {:.0}%", f.label, f.multiplier * 100.0));
                                    }
                                }
                                FireEligibility::Blocked(reason) => {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(245, 165, 65),
                                        format!("BLOCKED: {}", reason.badge_text()),
                                    );
                                }
                            }
                        });
                    });
            }
        }
    }

    // 5. AFTER-ACTION REVIEW (AAR) MODAL
    if sim_res.engine.world.mission_finished {
        egui::Window::new("After-Action Review (AAR)")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let victory = sim_res.engine.world.victory;
                let esc = &sim_res.engine.world.escalation;
                if victory {
                    ui.heading("MISSION ACCOMPLISHED");
                } else {
                    ui.heading("MISSION FAILED");
                }
                ui.separator();
                ui.label(format!("HVA Integrity: {:.0}%", hva_pct));
                ui.label(format!("Final Tension: {}/100 ({})", esc.tension, tier_def.name));
                ui.label(format!("Civilian Incidents: {}", esc.civilian_incidents));
                ui.label(format!("Deterrence Turnbacks: {}", esc.deterrence_turnbacks));
                ui.label(format!("Cross-Border Fires: {}", esc.cross_border_fires));
                ui.separator();
                if ui.button("Restart Mission").clicked() {
                    sim_res.reset();
                }
            });
    }
}
