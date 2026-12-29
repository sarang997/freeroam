# Fuel in Freeroam

Launch the native game with `cargo run --release --locked -p game`. Press **F10** or choose **Fuel** on the **M** map to start on the approach to the first station near Bhuntar. Repeating the shortcut visits the other sites. Green dots on the map mark stations.

Use either flared entrance, stop between the white lines beside a free dispenser and press **E** to switch off. Choose **Rs 500**, **10 L** or **Full tank**. Only amounts that fit are offered. The pump needs a moment to connect, then the litres and price rise together. You can stop early. Press **E** to restart. The cost is a displayed estimate in game rupees. There is no wallet yet.

Your diesel tank holds 57 L. The gauge turns amber below 15%. Fuel use varies with road speed and engine load. For the shortened map, a kilometre of driving counts as nine kilometres of fuel use. Idling uses game seconds. Running dry stops the engine. Holding **R** for recovery supplies 5 L if the tank is empty.

## Where the state lives

| Module | Responsibility |
| --- | --- |
| `world/src/himachal/stations.rs` | Chooses sites and defines the local coordinates, lane centres, terrain grade and solid obstacles. |
| `sim/src/fuel.rs` | Vehicle tanks, grades, station stock, sale amounts and delivery manifests. Quantities are litres. |
| `sim/src/journey/road_traffic/pumps.rs` | Decides which traffic joins a lane, follows the approach, waits, connects, transfers fuel and merges back. A visit reserves a place. |
| `scenery/src/town/stations.rs` | Compiles the static forecourt into the existing town tiles at two detail levels. |
| `game/src/life.rs`, `game/src/sound/pumps.rs`, `game/src/panel/fuel.rs` | Attendants, lighting, hose endpoints, pump audio and the driver controls. |

Station stock and the player tank survive map jumps during the session. Traffic uses a local pool. A vehicle leaving the simulated area releases its reservation. A replacement vehicle can resume an interrupted delivery using the outstanding cargo balance. Closing the game resets the session.

## Access from the road

Both driveways use the road material and meet the sloped concrete apron. On undivided roads a low-fuel driver on the opposite side can reserve an empty pump lane. The driver checks approaching traffic before turning across the road and waits up to seven seconds at the turn before continuing on the original route. After filling, the driver waits inside the station for both lanes to clear, then returns to the original direction. A median anywhere across either approach prevents the reservation. Tanker deliveries still come from the near side.

Stopped customers keep their collision bodies and transfer fuel on every simulation tick. Wheel forces and approach steering resume when they pull away.

## Supply

Two-lane stations store 4,000 L of petrol and 6,000 L of diesel. Three-lane stations store twice that. Cars and bikes use petrol. Jeeps, pickups, buses and lorries use diesel. The outermost lane takes diesel vehicles and tanker deliveries. The other lanes serve both grades.

At 25% stock or lower, a station requests a delivery. Each station can have one outstanding load of up to 3,500 L. The truck consumes its own diesel separately. A delivery credits stock only while unloading, at up to 45 L per second. A customer draws only what the dispenser, station and vehicle can transfer in that tick. A dry station can stop a sale partway through.

The active road supplies loaded tankers. To introduce physical depots later, reserve the quantity at the source when issuing a new manifest, give it a persistent trip ID and route it to the existing approach. Reattaching a local vehicle to that trip must reuse its remaining cargo. Distant transport and save files would need to persist the trip, station IDs and inventory together.

## Repeatable checks

Run from the repository root.

```sh
cargo test --release --locked --workspace
target/release/freeroam stations --hour 10 --folder out/stations
target/release/freeroam stations --hour 21 --folder out/stations/night
```

The capture command uses the game renderer. It measures three camera views, places the player in a bay, clicks the 10 L button and checks the completed sale. The screenshots include the queue, tanker, pump controls, transfer and receipt.

## Checking a slowdown

Run these after building the release game. The first command opens a regular game window. Use F10 and drive as usual. The other commands render offscreen.

```sh
target/release/freeroam --profile | tee /tmp/freeroam-drive.log
target/release/freeroam departure --wait 120
target/release/freeroam departure --wait 120 --hide-traffic
target/release/freeroam departure --wait 240
```

The live log reports about once a second after a three-second warmup. It gives the truck position, FPS, number of intervals over 20 ms, longest frame interval, peak game update time, peak surface acquisition wait, peak CPU encoding time, peak sampled scene GPU time, maximum pending terrain count and active and visible vehicle counts. Times are milliseconds. Maxima may come from different frames. A zero GPU measurement can mean no timestamp data. Surface acquisition can wait for normal display pacing.

The departure command parks at Bhuntar, fast-forwards traffic by the specified number of simulated seconds and drives out at 1920 × 1080. Ignore t=0 while rendering warms up. Each row covers 60 ticks. The frame column gives median, p95 and maximum wall time. GPU gives median and p95 scene time. CPU and simulation give p95 and maximum, with simulation included in CPU. The traffic switch hides vehicle drawing and keeps the same simulation. Compare similar positions along the drive using u and d in metres. This test omits the window, HUD and audio and does not reproduce heat buildup during a long play session.
