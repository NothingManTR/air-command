# Air Command: Baltic Shield

A user-friendly, native desktop modern air defense & tactical air-command game combining **Command: Modern Operations (CMO)** layered IADS/BVR/EMCON depth with **Air Defender** radar-scope tension, civilian air traffic IFF, and a dynamic **Escalation / De-escalation** system.

## Key Features (Milestone 1)

- **Realistic NATO Symbology (MIL-STD-2525D):** Blue (Friendly), Red (Confirmed Hostile), Yellow (Unknown/Suspect), Green (Civilian/Neutral) with plain-English tooltips.
- **Real-World Theater (Baltic Shield):** 500x500 km planar projection (~54°N–60°N, 17°E–26°E) with Baltic coastlines, territorial/ADIZ borders, commercial airways, and 1 km DEM elevation + 4/3-Earth radar horizon LOS occlusion.
- **Layered IADS & EMCON:** Long-Range SAM, SHORAD, and Mobile Search Radar with 3-state EMCON (`ACTIVE`, `DARK`, `AUTO_BLINK`), 1-click Doctrine (`SLS`, `SALVO_2`, `HOLD`, `WEAPONS_FREE`), and target filters (`Ignore Drones`).
- **Civilian Air Traffic & IFF:** Commercial airliners along Baltic airways; 1-click IFF Interrogation (`Unknown -> Civilian / Suspect`) and blue-on-white Escalation penalties.
- **5-Tier Dynamic Escalation Ladder (0–100):** Player actions shift in-mission AI Director aggression and ROE constraints.
- **Transparent Causality:** Hover `Pk %` factor breakdown and explicit firing-block badges (`OUT_OF_WEZ`, `RADAR_DARK`, `TERRAIN_MASKED`, `RELOADING`, `FILTERED`, `ROE_RESTRICTED`).

## Controls

- **Pan Camera:** `W/A/S/D` or Middle/Right Mouse Drag
- **Zoom Camera:** Mouse Wheel
- **Select Unit / Track:** Left Click
- **Tactical Pause:** `Space`
- **Time Compression:** `1` (1x), `2` (2x), `3` (5x), `4` (10x)

## Architecture

- `tools/map_baker.py` — Pure-Python offline Baltic Shield map & 1 km DEM baker -> `assets/maps/baltic_shield/theater.json`
- `crates/data` — Serde schemas, JSON asset loader, and cross-reference validation
- `crates/sim` — Pure Rust headless fixed-timestep (`dt = 0.1s`) deterministic simulation engine (0 GPU/Bevy dependencies)
- `crates/app` — Native Bevy 2D (`wgpu`) + `bevy_egui` tactical HUD & NATO renderer

## Build & Run

```bash
# 1. Bake map (already committed under assets/maps/baltic_shield/theater.json)
python3 tools/map_baker.py

# 2. Run headless tests & soak balance checks
cargo test --workspace

# 3. Launch native game
cargo run -p app
```
