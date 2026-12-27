# Places beside the road

Dhabas are the first of them. Petrol pumps, hotels, workshops, viewpoints and markets are meant to follow without another system. A place lives whether or not the player is there: it has hours, guests come and go, and vehicles from the ordinary traffic pull in.

## Who does what

| Part | File | Knows about |
| --- | --- | --- |
| Plan | `crates/world/src/himachal/establishments.rs` | What a place is and how it is laid out. Never changes while the game runs. |
| Parking layout | `crates/world/src/himachal/parking.rs` | Road-relative spaces shared by destinations. |
| Parking | `crates/sim/src/journey/road_traffic/visits.rs` | Which driver fancies a stop, who has which space, pulling in and merging out. |
| Manoeuvres | `crates/sim/src/journey/road_traffic/yard.rs` | Turning in, reversing, yielding and merging from rows. |
| Yard details | `crates/scenery/src/town/inns/parking.rs` | Static geometry baked into the nearby and distant town meshes. |
| Life | `crates/sim/src/journey/hospitality.rs`, `hospitality/guests.rs` | How busy it is, who is there and what each of them does. |
| Buildings | `crates/scenery/src/town/inns.rs` | Meshes of the four kinds and their furniture. No graphics card. |
| Bodies | `crates/scenery/src/models/people.rs` | One body for everybody, with clothes that can be left out. |
| Picture | `crates/render/src/people/` | Poses, clothes and colours, drawn as instances. |
| Sound | `crates/audio/src/tea.rs`, `crates/game/src/sound/dhabas.rs` | How things sound, and when they are heard. |
| Connection | `crates/game/src/life.rs` (`Hearths`) | Hands people, lamps, smoke and steam from the simulation to the picture. |

The simulation never asks the picture or the sound for anything. It leaves behind a list of people and a list of things that were heard (`Stirs`).

## A place

`Establishment` holds an identity that stays the same in every game, the road and the side of it, the frame of its yard, parking spaces, spots for people (`Nook`), furniture, lamps, the kettle and the chimney. `EstablishmentKind::habits` holds its hours, its services and which people it draws at which time.

In the frame of a yard `u` runs along the road the way its traffic drives, `v` runs out of the front door toward the road, and heights follow the ground.

How busy a place is comes from `demand`: the hour, its kind, how settled the land around it is, traffic, rain and snow. It needs no memory, so a place that nobody has looked at for hours is as busy as it should be.

## Near, far and out of sight

- Beyond 600 m a place is only its plan. Nothing runs.
- Within 470 m it wakes, already filled with the guests that suit the hour.
- Beyond 130 m people move in every fourth step.
- Bodies change to simpler ones at 9 m and 34 m, cast shadows up to 55 m, and fade out between 200 m and 235 m.

## A vehicle that stops

1. A driver who comes to a place thinks about it once. The kind of vehicle and the hour decide.
2. A free space that is long enough is reserved. The reservation is part of the driver's halt, so it cannot be left behind if the vehicle goes.
3. The driver signals, slows down, leaves the lane shortly before the space and stops clear of the tarmac.
4. The engine goes off, with its lamps, its shaking and its sound. Everybody gets out on their own side and walks to a table.
5. When they have finished they walk back, the engine starts, the driver signals and waits for a gap.

Drivers check the space again on approach. If the player takes it before the turn, the driver can continue down the road. During the turn a blocked driver waits for clearance.

## Parking for a new destination

| Site | Nose-in bays | Parallel bays |
| --- | ---: | ---: |
| Negi Tea Stall | 0 | 2 |
| Beas Cafe | 0 | 3 |
| Pahari Dhaba | 6 | 1 up to 9.5 m |
| Himalayan Highway Restaurant | 10 | 1 up to 11.5 m |

Spaces include manoeuvring clearance. A vehicle needs 0.3 m spare length. Capacity and occupancy differ with traffic, the hour, weather and free seats. Drivers prefer a short bay that fits, leaving the longer one available for larger vehicles when possible.

For another establishment, put `ParkingSpace::parallel` or `ParkingSpace::row` in its plan. Use a unique group per independent row in each place. The first argument to `row` is the road distance to its first centre. The direction is the travel side, +1 or −1. The last three arguments give the bay count, pitch and depth to the centre in metres from the pavement. The existing forecourts have 10.1 m to the centre, an aisle at 3.25 m and walls 3.15 m behind the centres. Check the whole footprint including the approach on the actual slope. The layout assumes an existing level shoulder on a fairly straight road.

At world load `Hospitality` registers these spaces with traffic. An independent destination can call `RoadTraffic::register_parking(place_id, road, way, &spaces)` with a unique nonzero ID, set its own berth demand and call `release` at the end of a visit. It needs its own visitor behaviour and site decorations. Booking, steering and leaving are shared. Registration runs before vehicles are assigned.

Drivers in one row take turns. Each follows a curved path traced by the rear axle, straightens into the bay and reverses along the same curve before looking for a gap. People leave along the sides and walk behind parked cars. The two wings can move independently. Wall sections contribute solid collision boxes. Paint, drains, signs and wheel stops are visual details.

## Adding a kind of place

1. Add it to `EstablishmentKind`, with its `habits`.
2. Write a function that lays it out from spaces, nooks and furniture.
3. Add its building to `inns.rs`.
4. Add a line to `PLACES`.

Traffic, guests, lamps, sounds and the checks in the tests follow from the plan. A new activity is an `Activity` in `guests.rs` and a pose for it in `pose.rs`.

## Left open for the game itself

- `Service` says what is on offer: chai, food, rest, water, lorry parking. Ordering, paying and resting can start from there.
- Every nook has a place and a direction, so a player on foot can take one as any guest does.
- `Somebody::role` tells staff from guests, for whoever is to be spoken to.
- `Establishment::id` stays the same, for whoever is to own a place or deliver to it.

## Trying it out

- F9 goes to the next dhaba.
- `switchback --dhaba beas --hour 18` starts beside one. It takes a number from 1 to 4 or part of a name or kind.
- `switchback dhabas --hours 13,19.3` takes pictures of all of them in `out/dhabas/now`.
- `switchback visit --dhaba beas` follows one vehicle from its arrival on.
- `switchback dhabas --time` measures what their life costs.
- `switchback dhabas --time --yard --only restaurant` times the wide view of both wings. People toggle on and off. Parking stays active in both cases.
- `cargo test --release -p sim --test hospitality` covers turnover, a player taking a bay, simultaneous releases and visitor behaviour.
