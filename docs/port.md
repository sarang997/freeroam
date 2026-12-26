# Moving the game into the native engine

The whole browser game at `~/4x4 multiplayer` ("the original") is being rebuilt here in Rust. It must play the same, look
better and cost less. This page is the contract that everyone who works on it follows.

## Rules

1. **The original is read-only.** Never write, build, install or run anything that writes inside `~/4x4 multiplayer`.
   Node 26 runs its TypeScript directly, so golden values come from scripts in `tools/golden/` here that import it by
   absolute path and write only into this repository.
2. **Stay inside the files you own.** Others are working in the same checkout at the same moment. Need a change elsewhere?
   Say so in your report, or message its owner.
3. **No git commands that change anything.** No stash, checkout, reset, clean, commit or branch.
4. **One build folder, one profile.** The disk is nearly full. Always `cargo … --release -p <your crate>` with the
   default target folder. Never set another target folder. Waiting a few seconds for the build lock is normal.
5. **Do not touch the Atlas viewer**: the package at the root (`src/`, `tests/`, `examples/`, `assets/himachal.world`,
   `assets/materials`). It is kept as it is, so that its benchmarks stay comparable.
6. Finish means it compiles without warnings, `cargo clippy --release -p <crate> --all-targets -- -D warnings` is clean, it
   has tests, and you say honestly what is missing. No `todo!()` is left behind unless you report it.

## Crates

| Crate | Ports | May use |
| --- | --- | --- |
| `world` | `packages/world` | nothing of ours |
| `sim` | `packages/sim` | world, rapier3d |
| `net` | `packages/netcode`, `packages/protocol`, `apps/server` | world, sim |
| `scenery` | the makers and painters in `apps/client/src/journey`, `valley`, `render`: they give meshes, instances and pictures in plain memory | world |
| `audio` | `apps/client/src/audio` | nothing of ours |
| `render` | everything that talks to the graphics card. Redesigned, not translated | world, scenery |
| `ui` | `apps/client/src/ui`. HUD, map, cards. egui 0.31 | world |
| `game` | `apps/client/src/{main,game,input,chase-camera,…}` | all |

## How to translate

- One TypeScript file becomes one Rust module with the same name in snake_case. Functions, fields and constants keep their
  names, in snake_case and SCREAMING_CASE, so that anyone can guess an API from the original without asking.
- `number` is `f64` in calculations, exactly as in JavaScript. Typed arrays keep their element type. World positions are
  `f64`. Results must match the original: write golden tests, with the tolerance that the maths allows. `Math.round`,
  `Math.imul`, `>>> 0` and `%` differ from their Rust look-alikes.
- `Vec3`, `Quat` are plain structs of `f64` in `world::types`. Optional values are `Option`, unions are enums, callbacks
  that only pass on events become queues that the owner drains.
- Shared, immutable things such as `Land` are used from many threads at once behind an `Arc`. No interior mutability in
  them except `OnceLock`. Scratch buffers belong to the caller or a `thread_local!`.
- Native is meant to be faster: no allocation per frame in steady state, `rayon` for making things, flat vectors, no
  trait objects in hot loops. But first make it right.
- Upstream crates may not be finished when you start. Publish your own public types and signatures first (bodies may be
  `todo!()` for a while), so that those who wait for you can compile.
- Comments say why, in short plain sentences. No em dashes. Do not translate comments that say nothing.

## Coordinates

Y up, −Z north, metres. The world is 43.5 × 59.7 km, so physics works in a window whose origin follows the truck
(`Roaming`), and the renderer draws relative to the eye. Whatever is kept on the graphics card is measured from the
corner of its own tile. An absolute position never reaches a shader as `f32`.

## Who owns what

| Owner | Files |
| --- | --- |
| land | `crates/world/src/{lib,noise,types,surfaces,trail,terrain}.rs`, `crates/world/src/himachal/` |
| truck | `crates/world/src/{highway,maps,proving_ground,roadside,valley}.rs`, `crates/sim/src/*.rs` |
| journey | `crates/sim/src/journey/` |
| net | `crates/net/` |
| audio | `crates/audio/` |
| ground | `crates/scenery/src/ground/`, later `crates/render/src/ground/` |
| town | `crates/scenery/src/{town,signs}/`, later `crates/render/src/{town,signs}/` |
| flora | `crates/scenery/src/{flora,models}/`, `crates/scenery/assets/`, later `crates/render/src/{flora,models}/` |
| ui | `crates/ui/` |
| lead | everything else: the workspace, `crates/scenery/src/{lib,mesh}.rs`, the core of `crates/render`, `crates/game` |

Golden scripts go to `tools/golden/<owner>-*.mjs`, their output to `crates/<crate>/tests/golden/`, well below 1 MB in all.

## Settled between owners

- `GameMap` owns `heights: Vec<f32>` and `ground: GroundLookup`, an enum: `Fixed(Box<dyn Lookup>)` for the valley and the
  proving ground, `Window { surfaces: Vec<u8>, water: Vec<f32> }` for the moving window, which writes into it (cells × cells,
  row-major by z, water is −inf on tarmac). `GameMap::surface_at` and `water_level_at` choose. `trait Lookup: Send + Sync {
  fn surface_at(&self, map: &GameMap, x: f64, z: f64) -> Surface; fn water_level_at(&self, map: &GameMap, x: f64, z: f64) -> f64; }`
- `Grid<'a> { size, cell_size, cells, heights: &'a [f32] }` is `Copy` and has `height_at`. `GameMap::grid()` makes one.
- `Surface` is a `#[repr(u8)]` enum with the original's numbers and `from_u8`. `StaticProp` is an enum.
- `SimWorld` owns `pub map: GameMap`. Trucks and `GroundQuery` borrow it per call and keep no handle to it.
- `SimWorld::step` = `begin_step(inputs)` (trucks, winch, traffic push) + `finish_step()` (physics, after-steps, tick). A journey
  runs `begin_step`, its traffic, whatever moves the window, `finish_step`, then its own after-steps. No callback, no `flow` field.
- `SimWorld::feel: Option<journey::weather::RoadFeel>` (Copy) and `SimWorld::origin: (f64, f64)` change what tyres feel on
  terrain, asked at the world position with the height of the cell's own corner.
- `GroundTile` and `Land` are `Send + Sync`. `RoadNet::nearest` and `spot` take `&self` and do not allocate.
  `road_index.within` keeps the original's order.

## Drawing: how a layer plugs into `render`

`render::Renderer` owns the frame. Everything visible is a `Layer` (`crates/render/src/core/renderer.rs`) with up to five calls
in each frame: `prepare` (upload, choose, light lamps), `compute`, `cast` (once per fresh shadow map), `draw` (solid), `blend`
(see-through, after the sky). `examples/core_preview.rs` is a complete small layer, and `Capture` saves pictures without a window.

- **Shaders.** `core.shader(label, &[parts])` puts `core/common.wgsl` in front. Fill a `Surface` with `surface(rel, normal, albedo,
  rough)`, call `lit(s)`, and return `finish(light, rel)`. That gives sun, shadows, sky, reflections, lamps, headlamps, air and
  exposure, all the same everywhere. Never write light without `finish` or `exposed`. `soaked` and `snowed` are for weather.
- **Places** are measured from the eye (`rel`). Store geometry relative to the corner of its patch in f32, keep the corner in f64,
  and send `view.rel(corner)` each frame. `wrapped(rel)` gives world coordinates that repeat every 4096 m: a pattern's period has
  to divide 4096.
- **Shadows** use the same vertex shader: in `cast`, group 0 holds the frame with `clip_from_rel` seen from the light. Group 0
  there has only bindings 0, 4, 5 and 6 (frame, samplers, noise).
- **Groups.** 0 is the frame, 1 is the layer's own material, 2 is an `InstanceField` (`core/instances.wgsl`). Bind `core.empty` where
  a layout skips one. A layer sets every group it uses, since others have drawn before it.
- **Many things** go through `InstanceField`: patches of instances, families with one to four levels, culled and chosen on the card
  for the picture and each shadow map. Do not loop over instances on the processor.
- **Loops and indices.** Shaders are compiled without wgpu's guards, which had made the shadow lookup cost 3 ms. Every loop has to
  end and every index has to be in range.
- **Pipelines** come from `core.pipeline(&Paint { .. })`. Depth is reversed. Triangles wind counter-clockwise seen from outside.
  Prefer `Opaque` to `Cutout`, since `discard` and alpha keep the card from skipping hidden pixels.
- **Budget** for the whole frame at 1920 × 1080 on an M3 Air is 11 ms, of which light, sky, bloom and film take about 2.7.
