# Switchback native · first milestone

Build a native landscape viewer that can be measured without starting the game.
Keep the browser project a read-only reference. Use the same copied map and
retain its attribution. Do not write into the game or register a worktree there.

1. Decode the full v1 map. Compare elevations, road samples and cover codes
   against the browser decoder, including lowlands, ridges and narrow valleys.
2. Compile a resident 16 m elevation and material field. Use one indexed grid
   with view-dependent quadtree selection. Cull conservatively and transition
   between resolutions without asynchronous loads or per-tile GPU allocation.
3. Draw terrain and sky with native Metal via wgpu. Light and haze must remain
   adjustable. Include diagnostic views and a free camera that works across
   the map and at altitude.
4. Add a native viewer with destination search, map and measurement tools.
   Keep rendering independent of window/input code. Support deterministic
   offscreen captures on the same renderer and benchmark a repeatable flight.
5. Verify correctness and performance on this Mac. Record what the test covers
   and what it does not. A bare landscape cannot establish a win over a game.

Defer driving, physics, full-detail road cuts, vehicles, buildings and game
simulation. Add streaming for larger datasets only if memory measurements
justify it. Keep a small, inspectable implementation until then.
