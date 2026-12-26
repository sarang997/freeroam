# Landscape renderer

Atlas has one scene renderer with two hosts. The desktop host adds input, a native resolution interface and presentation. The lab host draws to the same kind of colour and depth textures to capture an image or time a camera path. Both use Rust, wgpu's Metal backend and the same WGSL programs. The renderer does not own the event loop.

## Data and control flow

| Module | Responsibility | When it runs |
| --- | --- | --- |
| [world](../src/world.rs) | Decode the gzip v1 file, reconstruct coarse heights and sparse residuals, keep named places, hydrography and road profiles | Once |
| [terrain](../src/terrain.rs) | Compile the survey grid, approximate water coverage, derive normals and the east/west skyline | Once, parallel by row where possible |
| [textures](../src/render/textures.rs) | Upload fields, create noise and build filtered mip levels | Once |
| [scene](../src/scene.rs) | Camera, presets, placement, valley flight | Input or animation |
| [lod](../src/lod.rs) | Cull off-camera regions, choose patch footprints and emit compact instances | Every scene frame |
| [render](../src/render/mod.rs) | Update constants and visible instances, draw the forest shadow map, land, near rocks, optional trees and sky | Every scene frame |
| [viewer](../src/viewer/mod.rs) | Window, pacing, surface recovery, egui interface and controls | Desktop only |
| [lab](../src/lab.rs) | PNG readback, route benchmark and window pacing report | On request |

The world is embedded at compile time. It is copied from the game at revision `21bdde3`. The camera uses game metres, +Y for up and −Z for north. Saved place heights in this world are already scaled. The snowline control uses real-world elevation and the renderer converts it to the game's vertical scale.

### Why keep the landscape resident?

The current survey covers 43.52 by 59.712 game km. The source provides a 64 m grid plus 626 blocks of 16 m corrections. A 2721 × 3733 grid of 32-bit heights costs roughly 39 MiB on the CPU. This allows immediate elevation queries, including after a jump to another valley. The GPU receives a half-precision four-channel land texture and a four-channel 8-bit lighting texture. Together those cost about 116 MiB before mipmaps. Their temporary upload arrays are released after initialization. A two-channel 8-bit velocity field adds about 19 MiB. The original decoded survey and named features remain available.

Keeping this base resident avoids disk reads or rebuilding terrain on a camera jump. A future sub-metre road layer should stay local to the camera. The cost of making the entire grid ten times finer in each direction would be roughly 100 times as many samples.

### What changes when the camera moves?

1. Frustum planes reject quadtree nodes using conservative vertical bounds. The visible list reuses storage for up to 2,048 patch records of 16 bytes each. The 65,536 m root covers this particular map.
2. The terrain vertex shader places a 32 × 32 cell grid for each instance. Odd vertices move onto the coarser lattice before merging. Keep CPU split thresholds and shader morph distances in sync. A 4 m vertex interval near the camera interpolates the survey, it does not add measured detail.
3. The camera origin is subtracted before projection. Reversed floating-point depth places near geometry at depth one and sky at zero. This permits a single vista from a nearby hillside to distant ridges.
4. One indexed draw covers all selected terrain. Another repeats a [subdivided hull](../src/render/hull.rs) for the nearby rocks. Nearby conifers use a single instanced draw over candidate cells anchored in world coordinates. The final sky triangle is depth tested against the landscape. Shaders live in [terrain](../src/render/terrain.wgsl), [forest](../src/render/forest.wgsl) and [atmosphere](../src/render/atmosphere.wgsl).
5. The window composites the colour target and controls at the display's resolution. Changing the window size or scene pixel budget can recreate the target. The default budget is fixed and does not respond to frame times.

The sun follows an east–west arc so precomputed ridge angles can approximate terrain shadows. This approximation can miss narrow peaks. Rivers and lakes use coverage and height adjustments on the survey grid. Do not use the visual water or trees as collision geometry.

## Landscape detail in 0.2

* **Rock and vegetation.** Four 1024-square textures each pack horizontal and vertical normal components, luminance and ambient occlusion. [The offline packer](../scripts/materials.py) reads the 1K diffuse, DirectX normal and AO JPEGs for the [listed assets](../assets/LICENCE.txt). The runtime only needs the committed PNGs. It builds their mip chains once. Steep sections sample side projections. Meadows, gravel and rocks share lighting and fog. Extra vertex relief is bounded between −2 and +1.8 game metres.
* **Canopy.** Run `cargo run --release --example conifers` only to regenerate the tree atlas. The baker projects procedural branches into four masked images. The shader lights each with crown exposure, approximate facing, altitude and snow accumulation. Trees start fading at different distances up to 1.36 km. A separate [2048² depth tile](../src/render/shadows.rs) projects the silhouettes into sunlight with texel snapping and filtered comparisons. The edge fades out. This pass is skipped at night, above the forest, in debug views and when trees are disabled.
* **Banks.** One 42-vertex hull produces up to 80 triangles per [boulder](../src/render/scree.wgsl). The deformation seed is tied to the world cell and vertex index. The rocks taper out between 150 and 270 game metres. Beyond this range, the shader skips the near gravel and contact calculations.
* **Water.** During terrain compilation, each river segment writes its downhill direction and a grade-dependent speed. Areas with no current, including lakes, have neutral velocities. The [water shader](../src/render/water.wgsl) blends two looping flow phases, smaller ripples, sun glints and foam beside rocks. Eleven samples along the reflected direction estimate landscape colour. Trees, boulders and future vehicles are absent from reflections. Rendering does not simulate water depth, buoyancy or collision.

## Measuring changes

Build with `scripts/macos.sh`. Run the following from the repository root in separate trials. Keep the window visible. The dedicated profiling run ignores camera input and targets 60 Hz even if focus changes. Escape cancels the run.

```sh
SWITCHBACK_PROFILE_FLIGHT=1 "out/Switchback Atlas.app/Contents/MacOS/Switchback" --full-hd
target/release/switchback-native --bench 1800
target/release/switchback-native --bench 1800 --size 1920x1080
SWITCHBACK_SMOKE_DIR=out/smoke "out/Switchback Atlas.app/Contents/MacOS/Switchback"
```

**Desktop pacing.** After 60 warmup frames, the window runs the 85-second Kullu–Manali flight with the normal interface. It prints the intervals between completed application frames, including surface backpressure, then exits. They measure application pacing rather than physical display scanout. Check the unfocused count and reject interrupted runs.

**Offscreen.** The benchmark covers the same route in the requested frame count. The CPU measurement includes camera update, selection, encoding and submission. The GPU interval starts at the shadow pass when active and ends after the landscape pass, including trees, rocks and sky. The timer issues an asynchronous completion callback before resolving counters on Metal, so some frames go unsampled. Wall time includes a wait every three frames. CPU and GPU can overlap. Do not add those values or convert the pass time into a game frame rate.

**Smoke test.** The last command exercises the map, diagnostics, lighting, detail colours, wireframe and flight in the real window. It also changes the resolution twice, jumps to the river, captures seven images overall and then exits. Screenshot readbacks block, so use this mode only for visual checks.

### 0.2 on Apple M3

The 85-second Full HD valley flight measured **59.99 fps** across 5,100 application frame intervals. Median 16.666 ms, p95 17.145 ms, p99 17.509 ms, maximum 32.493 ms. Three intervals exceeded 25 ms and none exceeded 50 ms. The window was unfocused for 1,271 intervals. The dedicated benchmark retained its 60 Hz target throughout. An earlier interrupted flight was excluded.

| Offscreen resolution | GPU median / p95 | CPU median / p95 | Mean wall time |
| --- | --- | --- | --- |
| 1600 × 900 | 3.659 / 6.135 ms | 0.059 / 0.230 ms | 4.60 ms |
| 1920 × 1080 | 3.894 / 6.585 ms | 0.060 / 0.224 ms | 4.93 ms |

One 1,800-frame run per resolution, with 300 GPU samples each. These are short measurements on one machine. The measurements do not establish sustained performance under prolonged thermal load or with the rest of a driving game. The 0.2 GPU timing includes the added shadow pass, boulders, bank detail and water, unlike the earlier baseline.

### Original 0.1 M3 baseline

One local release run per configuration, default valley lighting, active conifers. The desktop scene measured 1606 × 896. After warmup, 5,099 frame intervals averaged **59.99 fps**. The median was 16.69 ms, p95 was 18.42 ms, p99 was 18.63 ms and the maximum was 32.93 ms. Two intervals exceeded 25 ms and none exceeded 50 ms. No frames were marked unfocused.

| Offscreen resolution | GPU median / p95 | CPU median / p95 | Mean wall time |
| --- | --- | --- | --- |
| 1600 × 900 | 1.397 / 1.745 ms | 0.040 / 0.074 ms | 1.82 ms |
| 1920 × 1080 | 1.481 / 3.689 ms | 0.043 / 0.237 ms | 2.26 ms |

Each offscreen run recorded 1,800 CPU and 300 GPU samples after 60 warmup frames. The median was 106 visible patches, with a maximum of 125. The default flight does not cover thermal soak, dense streets, rain, vehicle physics, traffic or multiplayer. For a comparison with the browser, match content, camera path, window resolution, lighting and quality settings first.

## Next slice

Build a short section of the Kullu–Manali road at driver height. Keep the road profile authoritative for the centreline, shoulders and future tyre contacts. Check bridge crossings separately from hillside cuts. Compare a low camera route in both directions for floating edges, depth flicker and detail transitions. Retain the existing flight and run both measurements before adding roadside props and traffic.
