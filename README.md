# Switchback Atlas

Explore Switchback's Himalayan terrain in a native macOS window. The Rust viewer reads a copy of the game's world, flies a repeatable path over the Beas valley and lets you study the light, terrain detail and cost of each frame. Version 0.1 is the landscape milestone. It has no dependency on the browser project, a running server or a network connection at runtime.

![Early morning mist above Malana, rendered by Atlas](docs/malana.jpg)

## Take a first flight

Open **out/Switchback Atlas.app**. Press **F** to follow the Kullu–Manali road from above. Press **L**, choose **Mist**, then move **Hour** from 6 to 9 to see how sunlight reaches the slopes. Switch to **Winter** at Rohtang La with **2**. Use **I** for timings and **H** for an unobstructed view.

| Control | Action |
| --- | --- |
| Drag or arrow keys | Look around |
| W A S D / Q E | Fly forward, left, back, right / descend, climb |
| Scroll / hold Shift | Change cruising speed / fly five times faster |
| M | Search 195 destinations or click the map to jump |
| O | Overhead view |
| 1 · 2 · 3 · 4 | Manali · Rohtang La · Kullu · Malana |
| 5 · 6 · 7 · 8 | Kaza · Jalori Pass · Chandratal · Delhi |
| F | Start or stop the 85-second valley flight. Manual movement takes over. |
| L / I | Landscape controls / frame inspector |
| F3 / F4 | Wireframe / colour by terrain detail level. Also available under L. |
| B / R | Bookmark or restore one scene, including lighting, for this session |
| H / Esc | Hide or show controls / dismiss panels or stop flight |

The renderer starts with a fixed 1.44 million pixel budget for the 3D image. The interface stays at the window's native resolution. Under **L**, scroll down to compare 720p, 900p, 1080p or native rendering. The labels describe pixel budgets, so the exact dimensions follow the window shape. The app targets 60 Hz while focused and 8 Hz in the background. It suspends redraws when fully occluded.

## What is in the scene

The entire scaled elevation map is available from startup, with land cover, river and lake masks, procedural conifers, drifting clouds, mountain shadows, valley mist and a controllable snowline. The 36 road traces are visible on the map and the flight uses their coordinates. There are no 3D road surfaces, road cuts, bridges, houses, vehicles or driving physics yet. Close to the ground, the 16 m terrain samples, simplified water and flat tree silhouettes are visible. Weather controls change appearance. They do not simulate precipitation or traction.

![Native controls and frame inspector in Manali during the screenshot test](docs/inspector.jpg)

## Build and run

Tested on an Apple M3 with Rust and Cargo 1.86. The macOS app script also uses the Swift compiler and Apple's icon and signing tools. It builds an ad hoc signed app for local use. The bundle and generated images are ignored by Git.

```sh
scripts/macos.sh
open "out/Switchback Atlas.app"
```

To run the viewer directly or render a PNG offscreen, use the release binary.

```sh
cargo build --release --locked
target/release/switchback-native --place 'Rohtang La' --weather winter
target/release/switchback-native --place Malana --weather mist --hour 7.1 --capture malana.png
target/release/switchback-native --overview --view relief --size 1920x1080 --capture relief.png
target/release/switchback-native --help
```

## Development

Read the [first milestone](PLAN.md) and [renderer and measurement notes](docs/engine.md). Run the CPU checks with the pinned dependencies.

```sh
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
```

The embedded [world](assets/himachal.world) is a snapshot. Changes in the browser game do not propagate automatically. Replace this copy deliberately and rebuild to update it. Keep the [map data notice](assets/LICENCE.txt) with the world. Roads, waters and places © OpenStreetMap contributors, heights from Copernicus DEM GLO-90, land cover from ESA WorldCover 2021. Distances and elevations are scaled for the game.
