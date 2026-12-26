//! What the game tells the interface, and what the interface asks of the game. Plain data only.
//!
//! The game keeps one [`Model`] for as long as it runs, writes into it before each frame, and passes it to `Ui::show`.

/// Which world is being driven.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DriveMode {
    /// From the plains to the high passes, along the real roads of Himachal.
    #[default]
    Journey,
    /// One valley with a trail to its top, which up to four can share.
    Valley,
}

/// How far the game has got.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    /// Behind a curtain. `share` runs from 0 to 1 where it is known.
    Loading { what: String, share: Option<f32> },
    #[default]
    Ready,
    /// Nothing can be drawn or driven any more.
    Fault { title: String, detail: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gear {
    Reverse,
    #[default]
    Neutral,
    Drive(u8),
}

/// The instruments.
#[derive(Clone, Debug, PartialEq)]
pub struct HudState {
    /// Metres a second over the ground.
    pub speed: f32,
    pub gear: Gear,
    pub rpm: f32,
    pub redline: f32,
    /// The transfer case as it is, and as the driver wants it. It only changes at low speed.
    pub low_range: bool,
    pub low_requested: bool,
    pub handbrake: bool,
    /// What most wheels stand on, such as "gravel". Empty when nothing should be said.
    pub surface: &'static str,
    /// Radians. Positive pitch is nose up, positive roll leans to the right.
    pub pitch: f32,
    pub roll: f32,
    /// 1 standing upright, 0 on its side.
    pub uprightness: f32,
    /// A wheel on the ground spins although the truck stands still.
    pub spinning: bool,
    /// 0 to 1 while R is held.
    pub recover: f32,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            speed: 0.0,
            gear: Gear::Neutral,
            rpm: 0.0,
            redline: 4400.0,
            low_range: false,
            low_requested: false,
            handbrake: false,
            surface: "",
            pitch: 0.0,
            roll: 0.0,
            uprightness: 1.0,
            spinning: false,
            recover: 0.0,
        }
    }
}

/// Where the truck is on the journey, in the coordinates of the whole world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TripState {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// 0 looks south, and it grows toward the east.
    pub yaw: f64,
    /// Goes up whenever the truck is set down somewhere else.
    pub moves: u32,
}

/// The sky over the truck. Shares run from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherState {
    /// Hour of the day, from 0 to 24.
    pub hour: f32,
    /// Real metres above the sea.
    pub altitude: f32,
    /// Degrees Celsius.
    pub warmth: f32,
    pub cloud: f32,
    pub rain: f32,
    pub snow: f32,
    pub fog: f32,
    pub dust: f32,
    pub thunder: f32,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self { hour: 8.0, altitude: 220.0, warmth: 20.0, cloud: 0.1, rain: 0.0, snow: 0.0, fog: 0.0, dust: 0.0, thunder: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunPhase {
    #[default]
    Lobby,
    Countdown,
    Running,
}

/// One driver's part in a timed run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunDriver {
    pub slot: usize,
    pub callsign: String,
    pub checkpoint: u32,
    pub recoveries: u32,
    /// Ticks from the start to the top, once there.
    pub finish: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunResult {
    pub ticks: u64,
    pub recoveries: u32,
    pub drivers: Vec<RunDriver>,
}

/// The timed run in the valley.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExpeditionState {
    pub phase: RunPhase,
    /// Slots of drivers who are ready for the next run.
    pub ready: Vec<usize>,
    /// Tick at which the current run starts or started, and the tick it is now.
    pub start: u64,
    pub tick: u64,
    pub roster: Vec<RunDriver>,
    /// The last finished run, until the next one departs.
    pub result: Option<RunResult>,
    /// Checkpoints on the map, how many are behind this truck, and the metres to the next.
    pub checkpoints: u32,
    pub checkpoint: u32,
    pub laps: u32,
    pub gate_metres: f32,
    /// Name of the next gate, if it has one.
    pub gate_name: String,
}

/// What a winch cable is doing, or could do, for this driver.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum TowState {
    #[default]
    None,
    /// This truck is stuck, and `partner` is near enough to pull it out.
    CanBePulled { partner: String },
    /// `partner` is stuck, and this truck is near enough.
    CanPull { partner: String },
    /// `partner` asks this driver for a pull.
    Asked { partner: String },
    /// This driver asked `partner`.
    Waiting { partner: String },
    /// `tension` is a share of the most that the winch can hold.
    Attached { partner: String, length: f32, tension: f32 },
}

/// Somebody in the shared drive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RosterEntry {
    pub slot: usize,
    pub callsign: String,
    pub connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinFailure {
    Full,
    Ended,
    Invite,
    Version,
    Busy,
    Offline,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum LobbyPhase {
    /// Alone.
    #[default]
    Solo,
    Connecting,
    /// Sharing a drive. `address` is what others need to join.
    Shared { address: String },
    /// The server holds the seat for this many more seconds.
    Reconnecting { seconds: u32 },
    Refused(JoinFailure),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LobbyState {
    /// Whether this world can be shared at all.
    pub available: bool,
    pub phase: LobbyPhase,
    /// Slot of this driver.
    pub own: usize,
    pub roster: Vec<RosterEntry>,
}

/// A callsign over another truck. `at` is in points from the top left corner of the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Label {
    pub slot: usize,
    pub text: String,
    pub at: [f32; 2],
    /// Metres from the eye.
    pub distance: f32,
}

/// How much work the graphics card is given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub quality: Quality,
    /// Share of the window's own pixels that are drawn, from 0.5 to 1.
    pub resolution: f32,
    pub shadows: Quality,
    /// Vehicles on the road, from 0 to 1.5 times the usual.
    pub traffic: f32,
    /// 0 to 1.
    pub volume: f32,
    pub muted: bool,
    pub fullscreen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { quality: Quality::Medium, resolution: 1.0, shadows: Quality::Medium, traffic: 1.0, volume: 0.8, muted: false, fullscreen: false }
    }
}

/// One wheel on the diagnostics panel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelReport {
    /// What it stands on, or nothing in the air.
    pub surface: Option<&'static str>,
    /// Metres that the spring is pressed, and the most it can be.
    pub compression: f32,
    pub travel: f32,
    /// Newtons.
    pub load: f32,
    /// 1 is the peak of the grip curve.
    pub slip: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NetReport {
    /// Milliseconds.
    pub round_trip: f32,
    /// Seconds since the newest snapshot.
    pub snapshot_age: f32,
    pub queued_bytes: usize,
    /// 95th percentile distance between prediction and server, in metres, alone and near others.
    pub correction: f32,
    pub event_correction: f32,
    pub late: u32,
    pub snapshots: u32,
    pub margin: i32,
}

/// Everything on the F3 panel. It only has to be filled while `Ui::wants_diagnostics` says so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagnostics {
    /// The newest frame intervals in milliseconds, oldest first.
    pub frames: Vec<f32>,
    /// Milliseconds of processor time in the last frame.
    pub cpu_ms: f32,
    pub mean_ms: f32,
    pub p95_ms: f32,
    /// Frames that took more than 50 ms.
    pub stalls: u32,
    /// Name and milliseconds of each pass on the graphics card.
    pub passes: Vec<(&'static str, f32)>,
    pub backend: String,
    /// Pixels that are drawn, and pixels of the window.
    pub drawn: [u32; 2],
    pub window: [u32; 2],
    pub draws: u32,
    pub triangles: u64,
    /// Tiles in view, in memory, and on their way.
    pub tiles_shown: u32,
    pub tiles_loaded: u32,
    pub tiles_pending: u32,
    /// Bytes on the graphics card, and of the whole process.
    pub gpu_bytes: u64,
    pub ram_bytes: u64,
    pub vehicles: u32,
    pub physics_hz: f32,
    pub tick: u64,
    pub dropped_seconds: f32,
    pub wheels: [WheelReport; 4],
    pub net: Option<NetReport>,
    /// What the server says about itself, if there is one.
    pub server: String,
}

/// Everything that the interface shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub mode: DriveMode,
    pub phase: Phase,
    /// Name of the place that the truck was last set down in.
    pub from: String,
    pub hud: HudState,
    /// Only on journeys.
    pub trip: Option<TripState>,
    pub weather: WeatherState,
    pub expedition: ExpeditionState,
    pub tow: TowState,
    pub lobby: LobbyState,
    pub labels: Vec<Label>,
    pub settings: Settings,
    pub diagnostics: Diagnostics,
}

/// What the player asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    /// Set the truck down beside a place at an hour of the day, in the world of that mode.
    Start { mode: DriveMode, place: String, hour: f32 },
    /// Put the start card away and drive from where the truck stands.
    Drive,
    /// Set the truck down beside a place, at the hour that it is.
    TravelTo { place: String },
    /// The driver chose where to go, or nowhere. Guiding there is done by the interface.
    SetDestination(Option<String>),
    /// Another screen came up. The pointer belongs to the game only on `Screen::Drive`.
    Opened(crate::Screen),
    Host { callsign: String },
    Join { callsign: String, address: String },
    /// Leave the shared drive, or stop trying to get back into it.
    Leave,
    /// Ready for a timed run, or not after all.
    Ready(bool),
    /// Leave the timed run.
    Withdraw,
    /// G: accept whoever asks for a pull, or ask the nearest truck.
    Tow,
    /// X: let go, decline or cancel.
    Release,
    SetMuted(bool),
    SetVolume(f32),
    SetQuality(Quality),
    SetResolution(f32),
    SetShadows(Quality),
    SetTraffic(f32),
    SetFullscreen(bool),
    /// Start over after a fault.
    Retry,
    Quit,
}
