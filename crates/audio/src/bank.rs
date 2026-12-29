//! Every sound in the game, and how to make it. Nothing is loaded: the player's own machine works them out at the start.

use super::engines::{bake_engine, EngineSpec, BIKE_ENGINE, CAR_ENGINE, JEEP_ENGINE, LORRY_ENGINE, TRUCK_ENGINE};
use super::{animals, cabin, journey_sounds as journey, strikes, tea, textures, wildlife};

const FULL: u32 = 44100;
const MOST: u32 = 32000;
const HALF: u32 = 22050;
/// Dull sounds need fewer samples.
const DULL: u32 = 11025;

/// A sound that comes in one or more takes, so that it is never quite the same twice.
struct Kind {
    name: &'static str,
    takes: u16,
    rate: u32,
    looped: bool,
    make: fn(f64, u64) -> Vec<f32>,
}

macro_rules! bank {
    ($($id:ident $name:literal $takes:literal $looped:ident $rate:ident $make:expr;)*) => {
        /// Every sound but the engines, which have a list of their own.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Name { $($id),* }

        const KINDS: &[Kind] = &[$(Kind { name: $name, takes: $takes, rate: $rate, looped: bank!(@ $looped), make: $make }),*];
    };
    (@ round) => { true };
    (@ once) => { false };
}

/// Runs of notes for the lorries' pressure horns, in semitones and beats.
const TUNES: [&[(f64, f64)]; 2] = [
    &[(0.0, 1.0), (4.0, 1.0), (7.0, 1.0), (4.0, 1.0), (9.0, 1.0), (7.0, 2.0)],
    &[(7.0, 1.0), (5.0, 1.0), (7.0, 1.0), (12.0, 1.0), (7.0, 1.0), (5.0, 1.0), (0.0, 2.0)],
];

bank! {
    // The truck.
    GravelCrunch "gravelCrunch" 1 round FULL |rate, _| textures::gravel_crunch(rate);
    GravelRoar "gravelRoar" 1 round FULL |rate, _| textures::gravel_roar(rate);
    TarmacRoar "tarmacRoar" 1 round MOST |rate, _| textures::tarmac_roar(rate);
    TreadHum "treadHum" 1 round MOST |rate, _| textures::tread_hum(rate);
    GrassSwish "grassSwish" 1 round MOST |rate, _| textures::grass_swish(rate);
    MudSquelch "mudSquelch" 1 round MOST |rate, _| textures::mud_squelch(rate);
    WaterSplash "waterSplash" 1 round MOST |rate, _| textures::water_splash(rate);
    StonePings "stonePings" 1 round MOST |rate, _| textures::stone_pings(rate);
    WindRush "windRush" 1 round HALF |rate, _| textures::wind_rush(rate);
    Squeal "squeal" 1 round MOST |rate, _| textures::squeal(rate);
    Rattle "rattle" 1 round MOST |rate, _| textures::rattle(rate);
    Thump "thump" 3 once MOST strikes::thump;
    Shift "shift" 2 once MOST strikes::shift;
    Knock "knock" 3 once MOST strikes::knock;
    BlowOff "blowOff" 1 once MOST |rate, _| strikes::blow_off(rate);
    Range "range" 1 once MOST |rate, _| strikes::range(rate);
    Handbrake "handbrake" 1 once MOST |rate, _| strikes::handbrake(rate);
    Crash "crash" 3 once MOST strikes::crash;
    Scrape "scrape" 2 once MOST strikes::scrape;
    Barrel "barrel" 2 once MOST strikes::barrel;
    Plunge "plunge" 1 once MOST |rate, _| strikes::plunge(rate);
    Pump "pump" 1 round DULL |rate, _| textures::pump(rate);
    Winch "winch" 1 round MOST |rate, _| textures::winch(rate);
    // Everyone else on the road.
    HornOwn "hornOwn" 1 round MOST |rate, _| strikes::horn(rate, &[410.0, 512.0], 1.1);
    HornCar "hornCar" 1 round MOST |rate, _| strikes::horn(rate, &[440.0, 550.0], 1.3);
    HornBus "hornBus" 1 round MOST |rate, _| strikes::horn(rate, &[262.0, 330.0, 392.0], 0.9);
    HornBike "hornBike" 1 round MOST |rate, _| strikes::horn(rate, &[404.0], 1.5);
    HornLorry "hornLorry" 2 once MOST |rate, take| strikes::musical_horn(rate, TUNES[take as usize], 0.105);
    AirBrake "airBrake" 1 once MOST |rate, _| strikes::air_brake(rate);
    BrakeGroan "brakeGroan" 1 once MOST |rate, _| strikes::brake_groan(rate);
    // The valley.
    PineWind "pineWind" 1 round HALF |rate, _| textures::pine_wind(rate);
    Creek "creek" 1 round MOST |rate, _| textures::creek(rate);
    Chirps "chirps" 5 once MOST wildlife::chirps;
    Thrush "thrush" 2 once HALF wildlife::thrush;
    Crow "crow" 3 once HALF wildlife::crow;
    Kite "kite" 2 once HALF wildlife::kite;
    Barbet "barbet" 1 once HALF |rate, _| wildlife::barbet(rate);
    Cuckoo "cuckoo" 1 once HALF |rate, _| wildlife::cuckoo(rate);
    Crickets "crickets" 1 round HALF |rate, _| textures::crickets(rate);
    TempleBell "templeBell" 1 once MOST |rate, _| strikes::temple_bell(rate);
    CowBell "cowBell" 2 once MOST strikes::cow_bell;
    Cooker "cooker" 1 once HALF |rate, _| strikes::cooker(rate);
    Kitchen "kitchen" 1 round HALF |rate, _| textures::kitchen(rate);
    Flags "flags" 1 round HALF |rate, _| textures::flags(rate);
    Flute "flute" 1 once HALF |rate, _| wildlife::flute(rate);
    // Signals of the timed run.
    Tick "tick" 1 once MOST |rate, _| strikes::chime(rate, &[0.0], 0.1);
    Go "go" 1 once MOST |rate, _| strikes::chime(rate, &[12.0, 19.0], 0.07);
    Gate "gate" 1 once MOST |rate, _| strikes::chime(rate, &[7.0, 12.0], 0.11);
    Finish "finish" 1 once MOST |rate, _| strikes::chime(rate, &[0.0, 4.0, 7.0, 12.0, 16.0], 0.13);
    // The way to Himachal.
    RainGround "rainGround" 1 round MOST |rate, _| journey::rain_ground(rate);
    RainRoof "rainRoof" 1 round HALF |rate, _| journey::rain_roof(rate);
    WetRoad "wetRoad" 1 round MOST |rate, _| journey::wet_road(rate);
    Gale "gale" 1 round DULL |rate, _| journey::gale(rate);
    BigRiver "bigRiver" 1 round HALF |rate, _| journey::big_river(rate);
    ThunderNear "thunderNear" 3 once HALF |rate, take| journey::thunder(rate, true, take);
    ThunderFar "thunderFar" 3 once DULL |rate, take| journey::thunder(rate, false, take);
    NightInsects "nightInsects" 1 round HALF |rate, _| animals::night_insects(rate);
    FieldCrickets "fieldCrickets" 1 round HALF |rate, _| animals::field_crickets(rate);
    Sparrows "sparrows" 1 round HALF |rate, _| animals::sparrows(rate);
    Rockfall "rockfall" 2 once HALF journey::rockfall;
    RockHit "rockHit" 3 once HALF journey::rock_hit;
    Splash "splash" 2 once HALF journey::splash;
    Hooves "hooves" 4 once HALF journey::hooves;
    Sheep "sheep" 4 once HALF animals::sheep;
    Goat "goat" 3 once HALF animals::goat;
    Cow "cow" 2 once HALF animals::cow;
    Yak "yak" 2 once HALF animals::yak;
    Mule "mule" 1 once HALF |rate, _| animals::mule(rate);
    StreetDog "streetDog" 2 once HALF animals::street_dog;
    ShepherdDog "shepherdDog" 2 once HALF animals::shepherd_dog;
    Monkey "monkey" 2 once HALF animals::monkey;
    Rooster "rooster" 2 once HALF animals::rooster;
    Koel "koel" 1 once HALF |rate, _| animals::koel(rate);
    Parakeet "parakeet" 2 once HALF animals::parakeet;
    Chough "chough" 2 once HALF animals::chough;
    Owl "owl" 1 once HALF |rate, _| animals::owl(rate);
    MuleBell "muleBell" 2 once HALF journey::mule_bell;
    FlockBells "flockBells" 1 round HALF |rate, _| journey::flock_bells(rate);
    LongHorns "longHorns" 1 once DULL |rate, _| journey::long_horns(rate);
    Puja "puja" 1 once HALF |rate, _| journey::puja(rate);
    ShrineBell "shrineBell" 1 once HALF |rate, _| journey::shrine_bell(rate);
    PrayerFlags "prayerFlags" 1 round HALF |rate, _| journey::prayer_flags(rate);
    TownMurmur "townMurmur" 1 round DULL |rate, _| journey::town_murmur(rate);
    Bazaar "bazaar" 1 round SPEECH |rate, _| journey::bazaar(rate);
    Shout "shout" 3 once HALF journey::shout;
    Whistle "whistle" 2 once HALF journey::whistle;
    Metro "metro" 1 round HALF |rate, _| journey::metro(rate);
    Fire "fire" 1 round HALF |rate, _| journey::fire(rate);
    // Not in the original.
    DryGravel "dryGravel" 1 round HALF |rate, _| cabin::dry_gravel(rate);
    SoftEarth "softEarth" 1 round HALF |rate, _| cabin::soft_earth(rate);
    Intake "intake" 1 round HALF |rate, _| cabin::intake(rate);
    Starter "starter" 1 once MOST |rate, _| cabin::starter(rate);
    EngineStop "engineStop" 1 once HALF |rate, _| cabin::engine_stop(rate);
    Cooling "cooling" 3 once MOST cabin::cooling;
    Relay "relay" 2 once MOST cabin::relay;
    Switch "switch" 1 once MOST |rate, _| cabin::switch(rate);
    PassBy "passBy" 2 once HALF cabin::pass_by;
    Wings "wings" 3 once HALF animals::wings;
    Murmur "murmur" 1 round DULL |rate, _| tea::murmur(rate);
    Stove "stove" 1 round DULL |rate, _| tea::stove(rate);
    Crockery "crockery" 3 once HALF tea::crockery;
    TeaGlass "teaGlass" 2 once HALF tea::glass;
    ChairLegs "chairLegs" 2 once DULL tea::chair;
    CarDoor "carDoor" 2 once DULL tea::car_door;
    Laugh "laugh" 2 once HALF tea::laugh;
}
const SPEECH: u32 = 16000;

/// Where the takes of each sound start in the row of all sounds.
const STARTS: [u16; KINDS.len() + 1] = {
    let mut starts = [0; KINDS.len() + 1];
    let mut k = 0;
    while k < KINDS.len() {
        starts[k + 1] = starts[k] + KINDS[k].takes;
        k += 1;
    }
    starts
};

/// One take of one sound, by its place in the row.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SoundId(pub(crate) u16);

impl Name {
    pub const fn takes(self) -> u16 {
        KINDS[self as usize].takes
    }

    pub const fn take(self, take: u16) -> SoundId {
        assert!(take < self.takes());
        SoundId(STARTS[self as usize] + take)
    }
}

impl From<Name> for SoundId {
    fn from(name: Name) -> Self {
        name.take(0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EngineName {
    Truck,
    Lorry,
    Jeep,
    Car,
    Bike,
}

pub const ENGINES: [EngineName; 5] = [EngineName::Truck, EngineName::Lorry, EngineName::Jeep, EngineName::Car, EngineName::Bike];
/// Samples a second in the loops of engines.
pub const ENGINE_RATE: u32 = 32000;
const TITLES: [&str; 5] = ["truck", "lorry", "jeep", "car", "bike"];
/// Loops of all the engines that come before each one in the row.
const BEFORE: [u16; 6] = {
    let mut before = [0; 6];
    let mut k = 0;
    while k < 5 {
        before[k + 1] = before[k] + (ENGINES[k].loads().len() * ENGINES[k].spec().speeds.len()) as u16;
        k += 1;
    }
    before
};

impl EngineName {
    pub const fn spec(self) -> &'static EngineSpec {
        match self {
            Self::Truck => &TRUCK_ENGINE,
            Self::Lorry => &LORRY_ENGINE,
            Self::Jeep => &JEEP_ENGINE,
            Self::Car => &CAR_ENGINE,
            Self::Bike => &BIKE_ENGINE,
        }
    }

    /// How hard each engine is recorded working. There are two sets to blend between: coasting, and pulling.
    pub const fn loads(self) -> &'static [f64] {
        match self {
            Self::Truck => &[0.0, 1.0],
            _ => &[0.0, 0.6],
        }
    }

    /// The loop at one of its loads and one of its speeds, both by number.
    pub const fn at(self, load: usize, speed: usize) -> SoundId {
        SoundId(STARTS[KINDS.len()] + BEFORE[self as usize] + (load * self.spec().speeds.len() + speed) as u16)
    }
}

/// How many sounds there are, without the two echoes.
pub const COUNT: usize = STARTS[KINDS.len()] as usize + BEFORE[5] as usize;

/// A finished sound, before it goes on the shelf.
pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub looped: bool,
    /// Engine speed at which an engine loop plays at its natural rate.
    pub rpm: Option<f64>,
}

pub fn all() -> impl Iterator<Item = SoundId> {
    (0..COUNT as u16).map(SoundId)
}

impl SoundId {
    fn kind(self) -> Option<(&'static Kind, u16)> {
        let k = STARTS.partition_point(|&start| start <= self.0) - 1;
        KINDS.get(k).map(|kind| (kind, self.0 - STARTS[k]))
    }

    fn engine(self) -> (EngineName, f64, f64) {
        let n = self.0 - STARTS[KINDS.len()];
        let engine = ENGINES[BEFORE.partition_point(|&before| before <= n) - 1];
        let k = (n - BEFORE[engine as usize]) as usize;
        let speeds = engine.spec().speeds;
        (engine, engine.loads()[k / speeds.len()], speeds[k % speeds.len()])
    }

    /// The name that the original gives it.
    pub fn name(self) -> String {
        match self.kind() {
            // The only take of a sound has a bare name, but for the mule, which was meant to have more.
            Some((kind, take)) if kind.takes > 1 || kind.name == "mule" => format!("{}{take}", kind.name),
            Some((kind, _)) => kind.name.to_owned(),
            None => {
                let (engine, load, speed) = self.engine();
                format!("{}.{load}.{speed}", TITLES[engine as usize])
            }
        }
    }

    /// Works the sound out. It comes out the same every time.
    pub fn bake(self) -> Sound {
        if let Some((kind, take)) = self.kind() {
            return Sound { samples: (kind.make)(f64::from(kind.rate), u64::from(take)), rate: kind.rate, looped: kind.looped, rpm: None };
        }
        let (engine, load, speed) = self.engine();
        let (samples, rpm) = bake_engine(engine.spec(), speed, load, f64::from(ENGINE_RATE), 5);
        Sound { samples, rate: ENGINE_RATE, looped: true, rpm: Some(rpm) }
    }
}
