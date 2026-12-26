//! Every screen that there is, filled as the game would fill it. The layout tests and the previews share them.
#![allow(dead_code)]

use egui::{vec2, Context, Event, FullOutput, Key, Modifiers, Pos2, RawInput, Rect};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use ui::*;
use world::{Land, PlaceKind, REAL_HEIGHT};

/// The land of the journey. The file is found where the game keeps it, or in the original game, which is only read.
pub fn land() -> Option<Arc<Land>> {
    static LAND: OnceLock<Option<Arc<Land>>> = OnceLock::new();
    LAND.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut places: Vec<PathBuf> = std::env::var_os("HIMACHAL_WORLD").map(PathBuf::from).into_iter().collect();
        places.push(root.join("../game/assets/worlds/himachal.world"));
        places.push(root.join("../world/assets/himachal.world"));
        if let Some(home) = std::env::var_os("HOME") {
            places.push(PathBuf::from(home).join("4x4 multiplayer/apps/client/public/worlds/himachal.world"));
        }
        let file = places.iter().find_map(|p| std::fs::read(p).ok())?;
        Some(Arc::new(Land::load(&file).expect("the world file can be read")))
    })
    .clone()
}

/// The truck standing on the road beside a place, `on` samples further along, facing up the road or down it.
pub fn beside(land: &Land, name: &str, on: i64, up: bool) -> TripState {
    let p = land.data.places.iter().find(|p| p.name == name).expect("a known place");
    let r = &land.roads[p.road];
    let i = (p.sample as i64 + on).clamp(1, r.count as i64 - 2) as usize;
    let way = if up { 1.0 } else { -1.0 };
    TripState { x: r.x[i], y: r.y[i], z: r.z[i], yaw: (r.hx[i] as f64 * way).atan2(r.hz[i] as f64 * way), moves: 1 }
}

pub struct Scene {
    pub name: &'static str,
    pub model: Model,
    /// Keys pressed one after another before anybody looks.
    pub keys: Vec<Key>,
    /// Where to go, chosen before anything else.
    pub to: Option<&'static str>,
    /// Where the pointer is, as a share of the window.
    pub pointer: Option<(f32, f32)>,
    pub typed: Option<&'static str>,
    /// Screen to open.
    pub screen: Option<Screen>,
    pub message: Option<&'static str>,
}

fn driving(land: Option<&Land>) -> Model {
    let mut m = Model { from: "Manali".into(), ..Model::default() };
    m.hud = HudState { speed: 13.4, gear: Gear::Drive(3), rpm: 2650.0, surface: "tarmac", pitch: 0.05, roll: 0.02, ..HudState::default() };
    m.weather = WeatherState { hour: 8.35, altitude: 1920.0, warmth: 14.0, ..WeatherState::default() };
    if let Some(land) = land {
        let trip = beside(land, "Manali", -420, true);
        m.weather.altitude = (trip.y * REAL_HEIGHT) as f32;
        m.trip = Some(trip);
    }
    m
}

fn valley() -> Model {
    let mut m = driving(None);
    m.mode = DriveMode::Valley;
    m.from = String::new();
    m.hud.surface = "gravel";
    m.lobby.available = true;
    m.expedition = ExpeditionState { checkpoints: 12, checkpoint: 2, gate_metres: 243.0, ..ExpeditionState::default() };
    m
}

fn four() -> Vec<RosterEntry> {
    ["Asha", "Tenzin", "Meher", "Bhanu Pratap"].iter().enumerate().map(|(slot, name)| RosterEntry { slot, callsign: (*name).into(), connected: slot != 2 }).collect()
}

fn shared() -> Model {
    let mut m = valley();
    m.lobby.phase = LobbyPhase::Shared { address: "192.168.1.24:7710".into() };
    m.lobby.roster = four();
    m
}

fn run(phase: RunPhase) -> ExpeditionState {
    let driver = |slot: usize, name: &str, checkpoint, finish| RunDriver { slot, callsign: name.into(), checkpoint, recoveries: u32::from(slot == 1), finish };
    ExpeditionState {
        phase,
        ready: vec![],
        start: 6000,
        tick: 6000 + 9130,
        roster: vec![driver(0, "Asha", 5, None), driver(1, "Tenzin", 4, None), driver(3, "Bhanu Pratap", 12, Some(9000))],
        result: None,
        checkpoints: 12,
        checkpoint: 5,
        laps: 0,
        gate_metres: 186.0,
        gate_name: String::new(),
    }
}

pub fn measured() -> Diagnostics {
    let frames = (0..240).map(|k| 15.2 + ((k * 37) % 17) as f32 * 0.09 + if k == 63 { 21.0 } else if k == 171 { 9.0 } else { 0.0 }).collect();
    let wheel = |k: f32, surface| WheelReport { surface, compression: 0.08 + 0.03 * k, travel: 0.3, load: 4100.0 + 700.0 * k, slip: 0.21 * k };
    Diagnostics {
        frames,
        cpu_ms: 4.6,
        mean_ms: 16.6,
        p95_ms: 17.4,
        stalls: 3,
        passes: vec![("shadows", 1.62), ("ground", 2.31), ("plants", 3.84), ("town", 1.12), ("water", 0.64), ("sky and air", 0.92), ("finish", 0.71), ("interface", 0.18)],
        backend: "Metal, Apple M3".into(),
        drawn: [1920, 1080],
        window: [2560, 1440],
        draws: 1284,
        triangles: 2_840_000,
        tiles_shown: 212,
        tiles_loaded: 348,
        tiles_pending: 6,
        gpu_bytes: 902 << 20,
        ram_bytes: 1330 << 20,
        vehicles: 46,
        physics_hz: 60.0,
        tick: 184_220,
        dropped_seconds: 0.0,
        wheels: [wheel(1.0, Some("tarmac")), wheel(2.0, Some("wet tarmac")), wheel(3.0, Some("deep mud")), wheel(5.0, None)],
        net: None,
        server: String::new(),
    }
}

/// Every screen, by name.
pub fn scenes(land: Option<&Arc<Land>>) -> Vec<Scene> {
    let land = land.map(|l| &**l);
    let scene = |name, model| Scene { name, model, keys: vec![], to: None, pointer: None, typed: None, screen: Some(Screen::Drive), message: None };
    let mut all = Vec::new();

    let mut first = driving(land);
    first.phase = Phase::Loading { what: "Reading the map".into(), share: Some(0.42) };
    all.push(Scene { screen: None, ..scene("loading", first) });
    let mut journey = driving(land);
    journey.phase = Phase::Loading { what: "On the way to Rohtang La".into(), share: None };
    all.push(Scene { screen: None, ..scene("travelling", journey) });
    let mut fault = driving(land);
    fault.phase = Phase::Fault { title: "Graphics stopped responding".into(), detail: "wgpu: Device lost: the command buffer exceeded its time limit.\n  in render::Frame::submit, pass \"ground\", 1920 × 1080".into() };
    all.push(Scene { screen: None, ..scene("fault", fault) });

    all.push(Scene { screen: None, ..scene("start", driving(land)) });
    all.push(Scene { screen: None, keys: vec![Key::Tab, Key::Tab, Key::Tab, Key::ArrowLeft], ..scene("start-keyboard", driving(land)) });
    all.push(Scene { screen: None, keys: vec![Key::Tab, Key::Tab, Key::Enter], ..scene("start-towns", driving(land)) });
    let mut v = valley();
    v.from = String::new();
    all.push(Scene { screen: None, ..scene("start-valley", v) });

    all.push(scene("drive", driving(land)));
    let mut rough = driving(land);
    rough.hud = HudState { speed: 2.1, gear: Gear::Drive(1), rpm: 3900.0, low_range: true, low_requested: true, surface: "deep mud", pitch: 0.31, roll: -0.22, ..HudState::default() };
    rough.weather = WeatherState { hour: 17.7, warmth: -3.0, snow: 0.7, cloud: 0.9, ..rough.weather };
    all.push(scene("drive-low-range", rough));
    let mut night = driving(land);
    night.hud = HudState { handbrake: true, low_requested: true, speed: 9.0, rpm: 800.0, gear: Gear::Reverse, ..night.hud };
    night.weather = WeatherState { hour: 21.2, cloud: 0.0, warmth: 6.0, ..night.weather };
    all.push(scene("drive-night", night));
    let mut stuck = driving(land);
    stuck.hud = HudState { speed: 0.0, spinning: true, recover: 0.45, uprightness: 0.2, pitch: 0.1, roll: 1.2, ..stuck.hud };
    all.push(scene("drive-recover", stuck));
    if land.is_some() {
        all.push(Scene { to: Some("Kasol"), message: Some("New route"), ..scene("drive-guided", driving(land)) });
        let mut turn = driving(land);
        turn.trip = land.map(|l| beside(l, "Bhuntar", 30, false));
        all.push(Scene { to: Some("Kasol"), ..scene("drive-turn", turn) });
        let mut wrong = driving(land);
        wrong.trip = land.map(|l| beside(l, "Mandi", 200, false));
        all.push(Scene { to: Some("Rohtang La"), ..scene("drive-wrong-way", wrong) });
    }
    let mut measured_scene = driving(land);
    measured_scene.diagnostics = measured();
    all.push(Scene { keys: vec![Key::F3], ..scene("diagnostics", measured_scene) });

    let mut online = shared();
    online.diagnostics = Diagnostics { net: Some(NetReport { round_trip: 24.0, snapshot_age: 0.031, queued_bytes: 0, correction: 0.012, event_correction: 0.044, late: 2, snapshots: 1880, margin: 3 }), server: "ok, step p95 0.41 ms, 4 drivers in 1 room".into(), ..measured() };
    all.push(Scene { keys: vec![Key::F3], ..scene("diagnostics-shared", online) });

    all.push(scene("valley", valley()));
    let mut meet = shared();
    meet.expedition.ready = vec![1, 3];
    meet.labels = vec![
        Label { slot: 1, text: "Tenzin".into(), at: [430.0, 300.0], distance: 22.0 },
        Label { slot: 3, text: "Bhanu Pratap".into(), at: [560.0, 330.0], distance: 60.0 },
    ];
    meet.tow = TowState::Asked { partner: "Tenzin".into() };
    all.push(scene("shared", meet));
    let mut pulled = shared();
    pulled.expedition = run(RunPhase::Running);
    pulled.tow = TowState::Attached { partner: "Tenzin".into(), length: 9.0, tension: 0.62 };
    all.push(scene("run", pulled));
    let mut count = shared();
    count.expedition = ExpeditionState { start: 6000, tick: 6000 - 100, ..run(RunPhase::Countdown) };
    all.push(scene("countdown", count));
    let mut done = shared();
    done.expedition = run(RunPhase::Lobby);
    done.expedition.result = Some(RunResult {
        ticks: 14_466,
        recoveries: 1,
        drivers: vec![RunDriver { slot: 0, callsign: "Asha".into(), finish: Some(14_466), ..Default::default() }, RunDriver { slot: 1, callsign: "Tenzin".into(), finish: Some(13_902), ..Default::default() }, RunDriver { slot: 3, callsign: "Bhanu Pratap".into(), finish: Some(12_020), ..Default::default() }],
    });
    done.expedition.roster = vec![];
    all.push(scene("result", done));
    let mut lost = shared();
    lost.lobby.phase = LobbyPhase::Reconnecting { seconds: 42 };
    all.push(scene("connection-lost", lost));
    let mut refused = valley();
    refused.lobby.phase = LobbyPhase::Refused(JoinFailure::Offline);
    all.push(Scene { screen: Some(Screen::Friends), ..scene("refused", refused) });

    all.push(Scene { screen: Some(Screen::Pause), ..scene("pause", shared()) });
    all.push(Scene { screen: Some(Screen::Settings), ..scene("settings", driving(land)) });
    all.push(Scene { screen: Some(Screen::Keys), ..scene("keys", driving(land)) });
    all.push(Scene { screen: Some(Screen::Credits), ..scene("credits", driving(land)) });
    all.push(Scene { screen: Some(Screen::Friends), ..scene("friends", valley()) });
    all.push(Scene { screen: Some(Screen::Friends), ..scene("friends-shared", shared()) });

    if land.is_some() {
        all.push(Scene { screen: Some(Screen::Map), ..scene("map", driving(land)) });
        all.push(Scene { screen: Some(Screen::Map), to: Some("Shimla"), ..scene("map-route", driving(land)) });
        all.push(Scene { screen: Some(Screen::Map), typed: Some("ka"), ..scene("map-search", driving(land)) });
        all.push(Scene { screen: Some(Screen::Map), keys: vec![Key::End], ..scene("map-whole", driving(land)) });
        let mut near = driving(land);
        near.trip = land.map(|l| beside(l, "Rohtang La", -260, true));
        all.push(Scene { screen: Some(Screen::Map), to: Some("Kaza"), keys: vec![Key::Home, Key::Plus, Key::Plus, Key::Plus], pointer: Some((0.7, 0.5)), ..scene("map-close", near) });
    }
    let _ = PlaceKind::City;
    all
}

/// Runs a screen without a window until it has come to rest, and returns the last frame.
pub struct Runner {
    pub ctx: Context,
    pub ui: Ui,
    pub size: egui::Vec2,
    pub pixels: f32,
    pub time: f64,
    pub actions: Vec<UiAction>,
    pub model: Model,
    /// Textures that came with any frame so far.
    pub textures: egui::TexturesDelta,
}

impl Runner {
    pub fn new(size: (f32, f32), pixels: f32, model: Model) -> Self {
        let ctx = Context::default();
        ctx.set_pixels_per_point(pixels);
        let ui = Ui::new(&ctx);
        Self { ctx, ui, size: vec2(size.0, size.1), pixels, time: 0.0, actions: vec![], model, textures: Default::default() }
    }

    pub fn frame(&mut self, events: Vec<Event>, under: impl FnOnce(&Context)) -> FullOutput {
        self.time += 1.0 / 60.0;
        let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, max_texture_side: Some(8192), ..Default::default() };
        raw.viewports.entry(raw.viewport_id).or_default().native_pixels_per_point = Some(self.pixels);
        self.ctx.begin_pass(raw);
        under(&self.ctx);
        let actions = self.ui.show(&self.ctx, &self.model);
        self.actions.extend(actions);
        let mut out = self.ctx.end_pass();
        self.textures.append(std::mem::take(&mut out.textures_delta));
        out
    }

    pub fn press(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }], |_| {});
        }
    }

    pub fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)], |_| {});
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }], |_| {});
        }
    }

    pub fn rest(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as usize {
            self.frame(vec![], |_| {});
        }
    }

    /// Sets up a scene and waits until everything stands still.
    pub fn play(scene: Scene, land: Option<&Arc<Land>>, size: (f32, f32), pixels: f32) -> Self {
        let Scene { model, keys, to, pointer, typed, screen, message, .. } = scene;
        let mut r = Self::new(size, pixels, model);
        if let Some(land) = land {
            r.ui.set_land(&r.ctx, land.clone());
        }
        r.rest(0.1);
        if let Some(to) = to {
            r.ui.set_destination(&r.ctx, &r.model, Some(to));
        }
        if let Some(screen) = screen {
            r.ui.open(&r.ctx, &r.model, Screen::Drive);
            r.rest(0.1);
            r.ui.open(&r.ctx, &r.model, screen);
        }
        r.rest(0.3);
        for key in keys {
            r.press(key);
            r.rest(0.35);
        }
        if let Some(text) = typed {
            r.press(Key::Tab);
            r.press(Key::Tab);
            r.press(Key::Tab);
            r.frame(vec![Event::Text(text.into())], |_| {});
        }
        if let Some((x, y)) = pointer {
            let at = Pos2::new(size.0 * x, size.1 * y);
            r.frame(vec![Event::PointerMoved(at)], |_| {});
        }
        if let Some(message) = message {
            r.ui.say(&r.ctx, message);
        }
        r.rest(3.0);
        r
    }

    /// Gives the threads that paint the relief time to finish.
    pub fn wait_for_relief(&mut self, seconds: f64) {
        let began = std::time::Instant::now();
        while began.elapsed().as_secs_f64() < seconds {
            self.frame(vec![], |_| {});
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}
