# Freeroam

An open world driving game set in Himachal, in the Indian Himalayas, on a custom engine written in Rust. Drive from the plains up to Spiti through towns, traffic, tunnels, fog and snow.

![The start screen, over the mountains around Kullu](docs/start.jpg)

## Play on a Mac

You need a Mac with Apple silicon (M1 or later) and macOS 12 or later.

1. Download **Freeroam-mac.zip** from the [latest release](../../releases/latest) and unzip it.
2. Open **Freeroam**. macOS will block it the first time, because the app is not notarised by Apple.
3. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

The first start can take half a minute with an empty window, because the game paints its trees and houses once and keeps them. After that it starts in a few seconds.

Press **Start**, or Enter, to fly down to your truck. Press Enter again to skip the flight.

| Key | Action |
| --- | --- |
| W S / A D | Throttle, brake and reverse / steer |
| Space | Handbrake |
| E | Start or stop the engine |
| R | Hold to put the truck back on the road |
| C / drag / scroll | Change camera / look around / zoom |
| M | Map, to start from anywhere |
| F10 | Next petrol pump |
| Esc | Pause, and see all the controls |

**If it runs slowly**, press **F2**, scroll down and choose **720p**. Press **I** to see the frame rate.

![A petrol pump at dusk](docs/petrol-pump.jpg)

![Sunrise over a foggy valley](docs/sunrise.jpg)

## Build it yourself

With [Rust](https://rustup.rs) installed:

```sh
cargo run --release -p game
```

`scripts/game.sh` makes the app and the zip.

![A village in the snow](docs/snow.jpg)

## Inside

| Crate | What it does |
| --- | --- |
| `world` | The map, roads, towns and everything fixed on the land |
| `sim` | Physics, traffic, weather, animals and fuel, in fixed steps |
| `scenery` | Meshes and textures, without a graphics API |
| `render` | The renderer, on wgpu and Metal |
| `audio` | Synthesised sound |
| `game` | The window, input, cameras and panels |

The package at the root is an earlier landscape viewer, described in [docs/atlas.md](docs/atlas.md).

## Credits

- Roads, rivers and places © OpenStreetMap contributors, under the [ODbL](https://opendatacommons.org/licenses/odbl/1-0/).
- Heights from Copernicus DEM GLO-90, © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by the European Union and ESA; all rights reserved.
- Land cover © ESA WorldCover project 2021 / contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium, CC BY 4.0.
- Surface scans from [Poly Haven](https://polyhaven.com), CC0.

See [assets/LICENCE.txt](assets/LICENCE.txt) for the details.
