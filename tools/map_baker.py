#!/usr/bin/env python3
"""
Offline pure-Python map baker for Air Command: Baltic Shield.
Projects approximate real-world Baltic coordinates (54°N–60°N, 17°E–26°E)
onto a 500x500 km local planar grid (origin at SW corner: 54.5°N, 17.0°E),
and generates:
  - vector landmasses & coastlines (Sweden, Gotland, Poland, Kaliningrad, Lithuania, Latvia, Estonia, Finland)
  - 12nm territorial waters & ADIZ borders
  - commercial ATS airways (Stockholm-Riga, Helsinki-Warsaw)
  - real-world HVAs & airbases (Riga, Liepaja, Siauliai, Tallinn, Palanga)
  - 1 km x 1 km (500 x 500) DEM elevation grid (meters) with coastal ridges & terrain contours
Output: assets/maps/baltic_shield/theater.json
"""

import json
import math
from pathlib import Path

LAT0 = 54.5
LON0 = 17.0
WIDTH_KM = 500.0
HEIGHT_KM = 500.0
GRID_RES_KM = 1.0
COLS = int(WIDTH_KM / GRID_RES_KM)
ROWS = int(HEIGHT_KM / GRID_RES_KM)

KM_PER_DEG_LAT = 111.132
KM_PER_DEG_LON = 111.320 * math.cos(math.radians(57.0))


def project(lon: float, lat: float) -> list[float]:
    x = round((lon - LON0) * KM_PER_DEG_LON, 2)
    y = round((lat - LAT0) * KM_PER_DEG_LAT, 2)
    return [x, y]


def point_in_poly(x: float, y: float, poly: list[list[float]]) -> bool:
    inside = False
    n = len(poly)
    j = n - 1
    for i in range(n):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if ((yi > y) != (yj > y)) and (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-12) + xi):
            inside = not inside
        j = i
    return inside


def gauss_ridge(x: float, y: float, x0: float, y0: float, x1: float, y1: float, width: float, height: float) -> float:
    dx = x1 - x0
    dy = y1 - y0
    len2 = dx * dx + dy * dy
    if len2 < 1e-6:
        d2 = (x - x0) ** 2 + (y - y0) ** 2
    else:
        t = max(0.0, min(1.0, ((x - x0) * dx + (y - y0) * dy) / len2))
        px = x0 + t * dx
        py = y0 + t * dy
        d2 = (x - px) ** 2 + (y - py) ** 2
    return height * math.exp(-d2 / (2.0 * width * width))


def main() -> None:
    root = Path(__file__).resolve().parent.parent
    out_path = root / "assets" / "maps" / "baltic_shield" / "theater.json"
    out_path.parent.mkdir(parents=True, exist_ok=True)

    # Approximate real-world Baltic landmass polygons (lon, lat)
    landmasses_geo = [
        {
            "name": "Sweden",
            "coords": [
                [16.2, 54.4], [17.1, 56.0], [16.8, 57.5], [17.8, 58.9],
                [18.7, 59.6], [17.9, 60.2], [16.0, 60.2], [16.0, 54.4],
            ],
        },
        {
            "name": "Gotland",
            "coords": [
                [18.15, 56.95], [18.70, 57.15], [19.05, 57.75],
                [18.85, 57.95], [18.30, 57.65], [18.10, 57.20],
            ],
        },
        {
            "name": "Baltic_Mainland_East",
            "coords": [
                # Poland coast -> Kaliningrad -> Lithuania -> Latvia -> Gulf of Riga -> Estonia -> Finland
                [16.5, 54.2], [18.4, 54.75], [19.6, 54.45], [20.0, 54.95],
                [21.05, 55.70], [21.00, 56.50], [21.75, 57.60], [22.60, 57.75],
                [23.20, 57.05], [24.10, 56.95], [24.40, 57.85], [24.45, 58.35],
                [23.55, 59.05], [24.75, 59.45], [26.80, 59.55], [26.80, 54.2],
            ],
        },
        {
            "name": "Saaremaa",
            "coords": [
                [21.85, 58.00], [22.90, 58.15], [23.05, 58.55], [22.05, 58.50],
            ],
        },
        {
            "name": "Hiiumaa",
            "coords": [
                [22.15, 58.75], [22.95, 58.82], [22.80, 59.05], [22.10, 58.95],
            ],
        },
        {
            "name": "Finland_South",
            "coords": [
                [21.3, 60.2], [23.0, 59.82], [25.0, 60.15], [26.8, 60.3],
                [26.8, 60.8], [21.3, 60.8],
            ],
        },
    ]

    landmasses = [
        {"name": lm["name"], "polygon": [project(lon, lat) for lon, lat in lm["coords"]]}
        for lm in landmasses_geo
    ]

    # Borders: Territorial / ADIZ / Kaliningrad boundary
    borders_geo = [
        {
            "name": "Kaliningrad_Border",
            "kind": "International",
            "points": [[19.6, 54.45], [21.0, 54.35], [22.8, 54.40], [22.8, 55.25], [21.2, 55.30], [20.6, 55.25]],
        },
        {
            "name": "Baltic_12nm_ADIZ",
            "kind": "ADIZ",
            "points": [
                [20.65, 55.30], [20.60, 56.55], [21.35, 57.70], [22.45, 57.95],
                [21.55, 58.35], [21.80, 59.15], [24.60, 59.65], [26.50, 59.70],
            ],
        },
        {
            "name": "Eastern_Border_Line",
            "kind": "International",
            "points": [[22.8, 54.40], [24.0, 55.0], [26.4, 56.0], [26.8, 57.8], [26.8, 59.5]],
        },
    ]

    borders = [
        {
            "name": b["name"],
            "kind": b["kind"],
            "points": [project(lon, lat) for lon, lat in b["points"]],
        }
        for b in borders_geo
    ]

    # Commercial ATS Airways (kept well inside the 500x500 km theater)
    airways_geo = [
        {
            "id": "AWY_L980",
            "name": "Stockholm-Riga Corridor (L980)",
            "width_km": 18.0,
            "waypoints": [[19.4, 58.2], [20.6, 57.8], [22.2, 57.4], [24.0, 56.95]],
        },
        {
            "id": "AWY_N858",
            "name": "Helsinki-Warsaw Corridor (N858)",
            "width_km": 18.0,
            "waypoints": [[24.5, 58.7], [23.8, 57.9], [22.8, 56.8], [22.0, 55.2]],
        },
    ]

    airways = [
        {
            "id": a["id"],
            "name": a["name"],
            "width_km": a["width_km"],
            "waypoints": [project(lon, lat) for lon, lat in a["waypoints"]],
        }
        for a in airways_geo
    ]

    # Real-world High Value Assets (HVAs)
    hvas_geo = [
        {"id": "HVA_RIGA", "name": "Riga Intl & C2 Hub", "kind": "CommandCenter", "lon": 23.97, "lat": 56.92, "max_hp": 100.0},
        {"id": "HVA_LIEPAJA", "name": "Liepaja Naval Port", "kind": "Port", "lon": 21.05, "lat": 56.51, "max_hp": 100.0},
        {"id": "HVA_SIAULIAI", "name": "Siauliai NATO Airbase", "kind": "Airbase", "lon": 23.39, "lat": 55.89, "max_hp": 100.0},
    ]
    hvas = [
        {
            "id": h["id"],
            "name": h["name"],
            "kind": h["kind"],
            "pos": project(h["lon"], h["lat"]),
            "max_hp": h["max_hp"],
        }
        for h in hvas_geo
    ]

    # Bake 500x500 1km DEM grid (meters above sea level)
    # Includes realistic Kurzeme / Samogitian / Vidzeme upland coastal ridges (180-320m)
    # that create real LOW-band radar masking corridors from sea approaches.
    kurzeme_p0 = project(21.4, 56.6)
    kurzeme_p1 = project(22.5, 57.3)
    vidzeme_p0 = project(24.8, 56.8)
    vidzeme_p1 = project(25.8, 57.4)
    samogitia_p0 = project(22.0, 55.6)
    samogitia_p1 = project(23.1, 56.1)
    gotland_p0 = project(18.3, 57.2)
    gotland_p1 = project(18.8, 57.7)

    land_polys = [lm["polygon"] for lm in landmasses]
    dem_heights: list[int] = []

    for row in range(ROWS):
        y = (row + 0.5) * GRID_RES_KM
        for col in range(COLS):
            x = (col + 0.5) * GRID_RES_KM
            on_land = any(point_in_poly(x, y, poly) for poly in land_polys)
            if not on_land:
                dem_heights.append(0)
                continue

            elev = 18.0
            elev += gauss_ridge(x, y, kurzeme_p0[0], kurzeme_p0[1], kurzeme_p1[0], kurzeme_p1[1], 16.0, 260.0)
            elev += gauss_ridge(x, y, samogitia_p0[0], samogitia_p0[1], samogitia_p1[0], samogitia_p1[1], 18.0, 240.0)
            elev += gauss_ridge(x, y, vidzeme_p0[0], vidzeme_p0[1], vidzeme_p1[0], vidzeme_p1[1], 22.0, 310.0)
            elev += gauss_ridge(x, y, gotland_p0[0], gotland_p0[1], gotland_p1[0], gotland_p1[1], 10.0, 85.0)
            # Subtle natural micro-undulation
            elev += 10.0 * math.sin(x * 0.09) * math.cos(y * 0.08)
            dem_heights.append(max(1, int(round(elev))))

    theater = {
        "id": "baltic_shield",
        "name": "Baltic Shield (54.5N-59.0N, 17.0E-25.5E)",
        "width_km": WIDTH_KM,
        "height_km": HEIGHT_KM,
        "landmasses": landmasses,
        "borders": borders,
        "airways": airways,
        "hvas": hvas,
        "dem": {
            "cols": COLS,
            "rows": ROWS,
            "cell_km": GRID_RES_KM,
            "heights_m": dem_heights,
        },
    }

    with out_path.open("w", encoding="utf-8") as f:
        json.dump(theater, f, separators=(",", ":"))

    size_kb = out_path.stat().st_size / 1024.0
    print(f"Baked {out_path} ({COLS}x{ROWS} DEM, {size_kb:.1f} KB)")


if __name__ == "__main__":
    main()
