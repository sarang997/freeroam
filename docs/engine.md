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
| [render](../src/render/mod.rs) | Update constants and visible instances, draw land, optional trees, then sky | Every scene frame |
| [viewer](../src/viewer/mod.rs) | Window, pacing, surface recovery, egui interface and controls | Desktop only |
| [lab](../src/lab.rs) | PNG readback, route benchmark and window pacing report | On request |

The world is embedded at compile time. It is copied from the game at revision `21bdde3`. The camera uses game metres, +Y for up and −Z for north. Saved place heights in this world are already scaled. The snowline control uses real-world elevation and the renderer converts it to the game's vertical scale.

### Why keep the landscape resident?

The current survey covers 43.52 by 59.712 game km. The source provides a 64 m grid plus 626 blocks of 16 m corrections. A 2721 × 3733 grid of 32-bit heights costs roughly 39 MiB on the CPU. This allows immediate elevation queries, including after a jump to another valley. The GPU receives a half-precision four-channel land texture and a four-channel 8-bit lighting texture. Together those cost about 116 MiB before mipmaps. Their temporary upload arrays are released after initialization. The original decoded survey and named features remain available.

Keeping this base resident avoids disk reads or rebuilding terrain on a camera jump. A future sub-metre road layer should stay local to the camera. The cost of making the entire grid ten times finer in each direction would be roughly 100 times as many samples.

### What changes when the camera moves?

1. Frustum planes reject quadtree nodes using conservative vertical bounds. The visible list reuses storage for up to 2,048 patch records of 16 bytes each. The 65,536 m root covers this particular map.
2. The terrain vertex shader places a 32 × 32 cell grid for each instance. Odd vertices move onto the coarser lattice before merging. Keep CPU split thresholds and shader morph distances in sync. A 4 m vertex interval near the camera interpolates the survey, it does not add measured detail.
3. The camera origin is subtracted before projection. Reversed floating-point depth places near geometry at depth one and sky at zero. This permits a single vista from a nearby hillside to distant ridges.
4. One indexed draw covers all selected terrain. Nearby conifers use a single instanced draw over candidate cells anchored in world coordinates. The final sky triangle is depth tested against the landscape. Shaders live in [terrain](../src/render/terrain.wgsl), [forest](../src/render/forest.wgsl) and [atmosphere](../src/render/atmosphere.wgsl).
5. The window composites the colour target and controls at the display's resolution. Changing the window size or scene pixel budget can recreate the target. The default budget is fixed and does not respond to frame times.

The sun follows an east–west arc so precomputed ridge angles can approximate terrain shadows. The approximation misses narrow peaks and does not cast shadows from movable objects. Rivers and lakes are coverage and height adjustments on the survey grid. Do not use the visual water or trees as collision geometry.

## Measuring changes

Build with `scripts/macos.sh`. Run the following from the repository root in separate trials. Keep the foreground window focused and leave the controls alone during the flight. Manual input can end the flight early.

```sh
SWITCHBACK_PROFILE_FLIGHT=1 "out/Switchback Atlas.app/Contents/MacOS/Switchback"
target/release/switchback-native --bench 1800
target/release/switchback-native --bench 1800 --size 1920x1080
SWITCHBACK_SMOKE_DIR=out/smoke "out/Switchback Atlas.app/Contents/MacOS/Switchback"
```

**Desktop pacing.** After 60 warmup frames, the window runs the 85-second Kullu–Manali flight with the normal interface. It prints the intervals between completed application frames, including surface backpressure, then exits. They measure application pacing rather than physical display scanout. Check the unfocused count and reject interrupted runs.

**Offscreen.** The benchmark covers the same route in the requested frame count. The CPU measurement includes camera update, selection, encoding and submission. The GPU timestamp covers only the landscape pass including trees and sky. The timer issues an asynchronous completion callback before resolving counters on Metal, so some frames go unsampled. Wall time includes a wait every three frames. CPU and GPU can overlap. Do not add those values or convert the pass time into a game frame rate.

**Smoke test.** The last command exercises the map, diagnostics, lighting, detail colours, wireframe and flight in the real window. It captures six images then exits. Screenshot readbacks block, so use this mode only for visual checks.

### Initial M3 observations

One local release run per configuration, default valley lighting, active conifers. The desktop scene measured 1606 × 896. After warmup, 5,099 frame intervals averaged **59.99 fps**. The median was 16.69 ms, p95 was 18.42 ms, p99 was 18.63 ms and the maximum was 32.93 ms. Two intervals exceeded 25 ms and none exceeded 50 ms. No frames were marked unfocused.

| Offscreen resolution | GPU median / p95 | CPU median / p95 | Mean wall time |
| --- | --- | --- | --- |
| 1600 × 900 | 1.397 / 1.745 ms | 0.040 / 0.074 ms | 1.82 ms |
| 1920 × 1080 | 1.481 / 3.689 ms | 0.043 / 0.237 ms | 2.26 ms |

Each offscreen run recorded 1,800 CPU and 300 GPU samples after 60 warmup frames. The median was 106 visible patches, with a maximum of 125. The default flight does not cover thermal soak, dense streets, rain, vehicle physics, traffic or multiplayer. For a comparison with the browser, match content, camera path, window resolution, lighting and quality settings first.

## Next slice

Build a short section of the Kullu–Manali road at driver height. Keep the road profile authoritative for the centreline, shoulders and future tyre contacts. Check bridge crossings separately from hillside cuts. Compare a low camera route in both directions for floating edges, depth flicker and detail transitions. Retain the existing flight and run both measurements before adding roadside props and traffic.
