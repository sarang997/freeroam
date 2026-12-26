//! Puts all sounds together. The game holds a [`Desk`] and says what it wants to hear. The [`Mixer`] belongs to the audio
//! thread, which never waits for the game and never asks for memory.

use glam::{DVec3, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::bank::{EngineName, SoundId};
use super::filters::{Lowpass, Shelf};
use super::library::Library;
use super::limiter::Limiter;
use super::param::{ring, Block, Param, Reader, Writer, QUANTUM, SILENCE};
use super::rooms::Rooms;

/// Metres per second.
const SPEED_OF_SOUND: f32 = 340.0;
/// Seconds that a level or a pitch takes to get most of the way to a new value.
pub const EASE: f32 = 0.035;
/// Nature is quiet next to an engine, so it gets a little help.
const NATURE: f32 = 1.9;
/// And as much more once the truck stands with its engine off.
const CALM: f32 = 0.7;
const MASTER: f32 = 1.12;
/// Above this a low-pass takes nothing away that matters.
const OPEN: f32 = 18500.0;
const VOICES: usize = 80;
const STRIPS: usize = 28;
/// Loops of the engine that has the most.
const LAYERS: usize = 16;
/// Seconds without a word from the game after which everything fades out.
const PATIENCE: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bus {
    /// The player's own truck.
    Own,
    /// Everything else on the ground.
    World,
    Nature,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    Sine,
    Triangle,
}

/// Where voices come out. Several of them may share one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Strip(u8);
/// The player's truck, and its engine, which sounds brighter from the front.
pub const OWN: Strip = Strip(0);
pub const BONNET: Strip = Strip(1);
/// The two sides of what is all around.
pub const SIDES: [Strip; 2] = [Strip(2), Strip(3)];
const FIXED: usize = 4;

#[derive(Clone, Copy)]
enum Source {
    Loop(SoundId),
    Once(SoundId),
    Engine(EngineName),
    Tone(Wave),
}

#[derive(Clone, Copy)]
struct Place {
    ears: [f32; 2],
    air: f32,
    wet: f32,
}

#[derive(Clone, Copy)]
enum Wish {
    Volume(f32, f32),
    Inside(f32),
    /// How far the game has gone quiet for the country to be heard, from 0 to 1.
    Calm(f32),
    Shelf(f32),
    Open(u8, Bus, Place),
    Move(u8, Place),
    /// `share` is how far into the sound it starts.
    Start { voice: u8, strip: u8, source: Source, share: f32, gain: f32, rate: f32, delay: f32 },
    Set { voice: u8, gain: f32, rate: f32, seconds: f32 },
    Rev { voice: u8, rpm: f32, load: f32, gain: f32, pitch: f32, seconds: f32 },
    /// A horn that is pressed a number of times.
    Toot { voice: u8, gain: f32, times: u8, seconds: f32 },
    Stop { voice: u8, seconds: f32 },
}

#[derive(Clone, Copy)]
struct Toot {
    gain: f32,
    times: u8,
    /// Frames that it is pressed and let go, and how far that has got.
    held: u32,
    rest: u32,
    at: u32,
}

#[derive(Clone, Copy)]
struct Voice {
    source: Option<Source>,
    strip: usize,
    gain: Param,
    rate: Param,
    /// Samples into the sound, or the share of the loop for engines and tones.
    at: f64,
    /// Frames before it starts.
    wait: f32,
    /// Ends once nothing is left of it.
    ending: bool,
    toot: Option<Toot>,
    layers: [Param; LAYERS],
}

impl Voice {
    const NONE: Self = {
        let still = Param::still();
        Self { source: None, strip: 0, gain: still, rate: still, at: 0.0, wait: 0.0, ending: false, toot: None, layers: [still; LAYERS] }
    };
}

struct Channel {
    bus: Bus,
    ears: [Param; 2],
    air: Lowpass<1>,
    wet: Param,
    /// Blocks until its filter has died away.
    alive: u32,
}

/// Everything on the audio thread's side.
pub struct Mixer {
    library: Arc<Library>,
    wishes: Reader<Wish>,
    clock: Arc<AtomicU64>,
    rate: f32,
    voices: [Voice; VOICES],
    strips: Vec<Channel>,
    blocks: Vec<Block>,
    heard: [bool; STRIPS],
    shelf: Shelf,
    rooms: Rooms,
    limiter: Limiter,
    /// What the world and nature lose when the listener is in a tunnel.
    outside: [Lowpass<2>; 2],
    nature: Param,
    inside: f32,
    calm: f32,
    own_echo: Param,
    volume: Param,
    awake: Param,
    /// Frames since the game last said anything.
    alone: f32,
    out: [Block; 2],
    left: usize,
}

/// Four points around a place, and a curve through them.
#[inline(always)]
fn curve(p: &[i16; 4], t: f32) -> f32 {
    let [a, b, c, d] = p.map(f32::from);
    let one = 0.5 * (c - a);
    let two = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let three = 0.5 * (d - a) + 1.5 * (b - c);
    (((three * t + two) * t + one) * t + b) * (1.0 / 32767.0)
}

#[inline(always)]
fn around(data: &[i16], i: usize) -> &[i16; 4] {
    data[i..i + 4].try_into().expect("four samples")
}

/// Between adding levels and adding powers, because neighbouring loops share their low notes but not their noise.
fn blend(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * FRAC_PI_2).sin().powf(1.35)
}

impl Mixer {
    fn new(library: Arc<Library>, wishes: Reader<Wish>, clock: Arc<AtomicU64>, rate: u32) -> Self {
        let r = rate as f32;
        let strips = (0..STRIPS)
            .map(|_| Channel { bus: Bus::Own, ears: [Param::level(0.0); 2], air: Lowpass::new(20000.0, 0.2, r), wet: Param::level(0.0), alive: 0 })
            .collect();
        let mut rooms = Rooms::new(&library, rate);
        rooms.ease(0.42, 0.0, 0.0);
        let mut mixer = Self {
            library, wishes, clock, rate: r,
            voices: [Voice::NONE; VOICES], strips, blocks: vec![SILENCE; STRIPS], heard: [false; STRIPS],
            shelf: Shelf::new(1100.0, r), rooms, limiter: Limiter::new(r),
            outside: [Lowpass::new(20000.0, 0.3, r); 2],
            nature: Param::level(NATURE), inside: 0.0, calm: 0.0, own_echo: Param::level(0.16), volume: Param::new(0.0, 1e-4), awake: Param::new(0.0, 1e-4),
            alone: f32::MAX, out: [SILENCE; 2], left: 0,
        };
        for (k, (pan, bus)) in [(0.0, Bus::Own), (0.0, Bus::Own), (-0.75, Bus::Nature), (0.75, Bus::Nature)].into_iter().enumerate() {
            // The truck is in the middle at full strength.
            let ears = if k < 2 { [1.0; 2] } else { [((1.0 - pan) * FRAC_PI_2 / 2.0).sin(), ((1.0 + pan) * FRAC_PI_2 / 2.0).sin()] };
            mixer.open(k, bus, Place { ears, air: 20000.0, wet: 0.0 });
        }
        mixer
    }

    fn open(&mut self, k: usize, bus: Bus, place: Place) {
        let s = &mut self.strips[k];
        s.bus = bus;
        s.alive = 0;
        s.air.clear();
        s.air.jump(place.air);
        s.wet.jump(place.wet);
        for (ear, to) in s.ears.iter_mut().zip(place.ears) {
            ear.jump(to);
        }
    }

    fn hear(&mut self, wish: Wish) {
        let rate = self.rate;
        match wish {
            Wish::Volume(to, seconds) => self.volume.ease(to, seconds * rate),
            Wish::Inside(inside) => {
                let time = 0.12 * rate;
                self.rooms.ease(0.42 * (1.0 - inside), 0.95 * inside, 0.12);
                self.own_echo.ease(0.16 + 0.5 * inside, time);
                self.outside[0].frequency.ease(20000.0 * 0.16f32.powf(inside), time);
                self.outside[1].frequency.ease(20000.0 * 0.03f32.powf(inside), time);
                self.inside = inside;
                self.nature.ease(NATURE * (1.0 - 0.75 * inside) * (1.0 + CALM * self.calm), time);
            }
            Wish::Calm(calm) => {
                self.calm = calm;
                self.nature.ease(NATURE * (1.0 - 0.75 * self.inside) * (1.0 + CALM * calm), 0.3 * rate);
            }
            Wish::Shelf(to) => self.shelf.gain.ease(to, 0.08 * rate),
            Wish::Open(k, bus, place) => self.open(k as usize, bus, place),
            Wish::Move(k, place) => {
                let time = 0.025 * rate;
                let s = &mut self.strips[k as usize];
                for (ear, to) in s.ears.iter_mut().zip(place.ears) {
                    ear.ease(to, time);
                }
                s.air.frequency.ease(place.air, time);
                s.wet.ease(place.wet, time);
            }
            Wish::Start { voice, strip, source, share, gain, rate: pace, delay } => {
                let at = match source {
                    Source::Loop(id) => f64::from(share) * self.library.get(id).len() as f64,
                    Source::Once(_) => 0.0,
                    Source::Engine(_) | Source::Tone(_) => f64::from(share),
                };
                self.voices[voice as usize] = Voice { source: Some(source), strip: strip as usize, gain: Param::level(gain), rate: Param::new(pace, 1e-5), at, wait: delay * rate, ..Voice::NONE };
            }
            Wish::Set { voice, gain, rate: pace, seconds } => {
                let v = &mut self.voices[voice as usize];
                v.gain.ease(gain, seconds * rate);
                v.rate.ease(pace, seconds * rate);
            }
            Wish::Rev { voice, rpm, load, gain, pitch, seconds } => {
                let v = &mut self.voices[voice as usize];
                let Some(Source::Engine(engine)) = v.source else { return };
                let (speeds, loads) = (engine.spec().speeds, engine.loads().len());
                let mut low = 0;
                while low + 2 < speeds.len() && f64::from(rpm) > speeds[low + 1] {
                    low += 1;
                }
                let between = ((f64::from(rpm) / speeds[low]).ln() / (speeds[low + 1] / speeds[low]).ln()) as f32;
                for l in 0..loads {
                    let by_load = if loads == 1 { 1.0 } else { blend(if l == 0 { 1.0 - load } else { load }) };
                    for s in 0..speeds.len() {
                        let by_speed = if s == low { blend(1.0 - between) } else if s == low + 1 { blend(between) } else { 0.0 };
                        v.layers[l * speeds.len() + s].ease(gain * by_load * by_speed, seconds * rate);
                    }
                }
                v.rate.ease(rpm * pitch, seconds * rate);
            }
            Wish::Toot { voice, gain, times, seconds } => {
                self.voices[voice as usize].toot = Some(Toot { gain, times, held: (seconds * rate) as u32, rest: (0.13 * rate) as u32, at: 0 });
            }
            Wish::Stop { voice, seconds } => {
                let v = &mut self.voices[voice as usize];
                v.gain.ease(0.0, seconds / 3.0 * rate);
                (v.ending, v.toot) = (true, None);
            }
        }
    }

    /// Fills what the device asks for. Channels beyond the second stay silent.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        for frame in out.chunks_exact_mut(channels) {
            if self.left == 0 {
                self.block();
                self.left = QUANTUM;
            }
            let at = QUANTUM - self.left;
            let [l, r] = [self.out[0][at], self.out[1][at]];
            self.left -= 1;
            match frame {
                [one] => *one = (l + r) * 0.5,
                [a, b, rest @ ..] => {
                    (*a, *b) = (l, r);
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
        self.clock.fetch_add((out.len() / channels) as u64, Ordering::Release);
    }

    fn block(&mut self) {
        self.alone += QUANTUM as f32;
        while let Some(wish) = self.wishes.pop() {
            self.alone = 0.0;
            self.hear(wish);
        }
        // A game that is stuck or hidden must not leave its engine droning.
        let awake = if self.alone > PATIENCE * self.rate { 0.0 } else { 1.0 };
        if self.awake.target() != awake {
            self.awake.ease(awake, 0.08 * self.rate);
        }
        self.out = [SILENCE; 2];
        if self.volume.silent() || self.awake.silent() {
            return self.idle();
        }

        self.heard = [false; STRIPS];
        for k in 0..VOICES {
            self.speak(k);
        }
        let mut echo = SILENCE;
        let mut buses = [[SILENCE; 2]; 3];
        for (k, s) in self.strips.iter_mut().enumerate() {
            if self.heard[k] {
                s.alive = 40;
            } else if s.alive == 0 {
                s.ears.iter_mut().for_each(Param::skip);
                s.wet.skip();
                s.air.skip();
                continue;
            } else {
                s.alive -= 1;
                self.blocks[k] = SILENCE;
            }
            let block = &mut self.blocks[k];
            if k == BONNET.0 as usize {
                self.shelf.run(block);
            }
            if s.air.frequency.value() < OPEN {
                s.air.run([block]);
            } else {
                s.air.skip();
            }
            let mut gains = SILENCE;
            for (ear, out) in s.ears.iter_mut().zip(&mut buses[s.bus as usize]) {
                ear.run(&mut gains);
                for i in 0..QUANTUM {
                    out[i] += block[i] * gains[i];
                }
            }
            if !s.wet.silent() {
                s.wet.run(&mut gains);
                for i in 0..QUANTUM {
                    echo[i] += block[i] * gains[i];
                }
            }
        }

        let [own, world, nature] = &mut buses;
        let mut gains = SILENCE;
        self.own_echo.run(&mut gains);
        for i in 0..QUANTUM {
            echo[i] += (own[0][i] + own[1][i]) * 0.5 * gains[i];
        }
        self.nature.run(&mut gains);
        for ear in nature.iter_mut() {
            for i in 0..QUANTUM {
                ear[i] *= gains[i];
            }
        }
        for (filter, bus) in self.outside.iter_mut().zip([&mut *world, &mut *nature]) {
            if filter.frequency.value() < OPEN {
                let [l, r] = bus;
                filter.run([l, r]);
            } else {
                filter.skip();
            }
        }
        for ear in 0..2 {
            for i in 0..QUANTUM {
                self.out[ear][i] = own[ear][i] + world[ear][i] + nature[ear][i];
            }
        }
        self.rooms.run(&echo, &mut self.out);
        for v in self.out.iter_mut().flatten() {
            *v *= MASTER;
        }
        self.limiter.run(&mut self.out);
        let mut awake = SILENCE;
        self.volume.run(&mut gains);
        self.awake.run(&mut awake);
        for ear in &mut self.out {
            for i in 0..QUANTUM {
                ear[i] = (ear[i] * gains[i] * awake[i]).clamp(-1.0, 1.0);
            }
        }
    }

    /// Nobody can hear anything, so only what has an end goes on.
    fn idle(&mut self) {
        self.volume.skip();
        self.awake.skip();
        for v in &mut self.voices {
            v.gain.skip();
            v.rate.skip();
            v.toot = None;
            if v.ending || matches!(v.source, Some(Source::Once(_))) {
                v.source = None;
            }
        }
    }

    fn speak(&mut self, k: usize) {
        let v = &mut self.voices[k];
        let Some(source) = v.source else { return };
        if v.wait > 0.0 {
            v.wait -= QUANTUM as f32;
            return;
        }
        if let Some(toot) = &mut v.toot {
            let on = toot.at < toot.held;
            let to = if on { toot.gain } else { 0.0 };
            if v.gain.target() != to {
                v.gain.ease(to, if on { 0.006 } else { 0.012 } * self.rate);
            }
            toot.at += QUANTUM as u32;
            if toot.at >= toot.held + toot.rest {
                toot.at = 0;
                toot.times = toot.times.saturating_sub(1);
                if toot.times == 0 {
                    (v.toot, v.ending) = (None, true);
                }
            }
        }
        if v.ending && v.gain.value() < 1e-4 {
            v.source = None;
            return;
        }
        // The pitch moves in a straight line within each block.
        let from = v.rate.value();
        v.rate.skip();
        let turn = (v.rate.value() - from) / QUANTUM as f32;
        let quiet = v.gain.silent() && !matches!(source, Source::Engine(_));
        let mut sound = SILENCE;
        match source {
            Source::Loop(id) | Source::Once(id) => {
                let sample = self.library.get(id);
                let (data, len) = (sample.data(), sample.len() as f64);
                let scale = f64::from(sample.rate) / f64::from(self.rate);
                if quiet {
                    v.at = (v.at + f64::from(from) * scale * QUANTUM as f64) % len;
                    return;
                }
                let (mut at, mut step, more) = (v.at, f64::from(from) * scale, f64::from(turn) * scale);
                for out in &mut sound {
                    if at >= len {
                        if !sample.looped {
                            v.source = None;
                            break;
                        }
                        at -= len;
                    }
                    let i = at as usize;
                    *out = curve(around(data, i), (at - i as f64) as f32);
                    at += step;
                    step += more;
                }
                v.at = at;
            }
            Source::Engine(engine) => {
                // Every loop covers the same number of cycles, so one share of the way serves for all of them.
                let first = self.library.get(engine.at(0, 0));
                let scale = 1.0 / (first.rpm * first.seconds() * f64::from(self.rate));
                let (start, step, more) = (v.at, f64::from(from) * scale, f64::from(turn) * scale);
                let speeds = engine.spec().speeds.len();
                for (n, layer) in v.layers[..engine.loads().len() * speeds].iter_mut().enumerate() {
                    if layer.silent() {
                        continue;
                    }
                    let mut gains = SILENCE;
                    layer.run(&mut gains);
                    let sample = self.library.get(engine.at(n / speeds, n % speeds));
                    let (data, len) = (sample.data(), sample.len() as f64);
                    let (mut at, mut step, more) = (start * len, step * len, more * len);
                    for (out, gain) in sound.iter_mut().zip(&gains) {
                        if at >= len {
                            at -= len;
                        }
                        let i = at as usize;
                        *out += gain * curve(around(data, i), (at - i as f64) as f32);
                        at += step;
                        step += more;
                    }
                }
                let n = QUANTUM as f64;
                v.at = (start + step * n + more * n * (n - 1.0) / 2.0).fract();
            }
            Source::Tone(wave) => {
                let scale = 1.0 / self.rate;
                let (mut at, mut step) = (v.at as f32, from * scale);
                for out in &mut sound {
                    *out = match wave {
                        Wave::Sine => (at * TAU).sin(),
                        Wave::Triangle => 1.0 - 4.0 * ((at + 0.25).fract() - 0.5).abs(),
                    };
                    at = (at + step).fract();
                    step += turn * scale;
                }
                v.at = f64::from(at);
                if quiet {
                    return;
                }
            }
        }
        let mut gains = SILENCE;
        v.gain.run(&mut gains);
        let (block, heard) = (&mut self.blocks[v.strip], &mut self.heard[v.strip]);
        if *heard {
            for i in 0..QUANTUM {
                block[i] += sound[i] * gains[i];
            }
        } else {
            *heard = true;
            for i in 0..QUANTUM {
                block[i] = sound[i] * gains[i];
            }
        }
    }
}

/// A loop, an engine or a tone that the game holds on to.
#[derive(Debug)]
pub struct Held {
    voice: u8,
    gain: f32,
    rate: f32,
}

/// How a sound is played once.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub gain: f32,
    pub rate: f32,
    /// Seconds before it starts.
    pub delay: f32,
}

impl Hit {
    pub const fn new(gain: f32, rate: f32) -> Self {
        Self { gain, rate, delay: 0.0 }
    }
    pub const fn after(self, delay: f32) -> Self {
        Self { delay, ..self }
    }
}

/// A place that sound comes from.
#[derive(Debug)]
pub struct Spot {
    pub strip: Strip,
    /// Metres within which it is no louder than on its own, and how much of it goes into the echo.
    near: f32,
    wet: f32,
}

/// What the game holds. Nothing here waits, and a wish that finds no room is simply not heard.
pub struct Desk {
    wishes: Writer<Wish>,
    library: Arc<Library>,
    clock: Arc<AtomicU64>,
    rate: f64,
    /// When each voice and each strip is free again, in frames. `u64::MAX` while somebody holds it.
    voices: [u64; VOICES],
    strips: [u64; STRIPS],
    pub eye: DVec3,
    right: Vec3,
    forward: Vec3,
    drift: Vec3,
    inside: f32,
    calm: f32,
    volume: f32,
    luck: u64,
}

/// Both ends of a new mixer.
pub fn desk(library: Arc<Library>, rate: u32) -> (Desk, Mixer) {
    let (writer, reader) = ring(4096);
    let clock = Arc::new(AtomicU64::new(0));
    let mixer = Mixer::new(library.clone(), reader, clock.clone(), rate);
    let mut strips = [0; STRIPS];
    strips[..FIXED].fill(u64::MAX);
    let desk = Desk {
        wishes: writer, library, clock, rate: rate.into(), voices: [0; VOICES], strips,
        eye: DVec3::ZERO, right: Vec3::NEG_X, forward: Vec3::Z, drift: Vec3::ZERO, inside: 0.0, calm: 0.0, volume: -1.0, luck: 0x9e37_79b9_7f4a_7c15,
    };
    (desk, mixer)
}

impl Desk {
    fn frames(&self) -> u64 {
        self.clock.load(Ordering::Acquire)
    }

    /// Seconds that have been played.
    pub fn now(&self) -> f64 {
        self.frames() as f64 / self.rate
    }

    /// Anything from 0 to 1.
    pub fn luck(&mut self) -> f32 {
        self.luck ^= self.luck << 13;
        self.luck ^= self.luck >> 7;
        self.luck ^= self.luck << 17;
        (self.luck >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.luck()
    }

    pub fn take(&mut self, name: super::bank::Name) -> SoundId {
        let n = name.takes();
        name.take(((self.luck() * f32::from(n)) as u16).min(n - 1))
    }

    /// Voices in use, for whoever wants to know.
    pub fn busy(&self) -> usize {
        let now = self.frames();
        self.voices.iter().filter(|until| **until > now).count()
    }

    fn free(slots: &[u64], now: u64) -> Option<usize> {
        slots.iter().position(|until| *until <= now)
    }

    fn after(&self, seconds: f32) -> u64 {
        // The audio thread may only hear of it with its next buffer.
        self.frames() + ((f64::from(seconds) + 0.15) * self.rate) as u64
    }

    /// Lets the audio thread hear everything that was asked for. Call it with every picture, for without it all goes quiet.
    pub fn publish(&mut self) {
        // A wish that changes nothing keeps the mixer awake.
        self.wishes.push(Wish::Volume(self.volume.max(0.0), 0.06));
        self.wishes.publish();
    }

    /// From 0 to 1. Loudness is heard by ratio, so it follows a curve.
    pub fn volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0).powf(1.7);
    }

    /// From 0 in the open to 1 deep in a tunnel.
    pub fn inside(&mut self, inside: f32) {
        if (inside - self.inside).abs() > 0.004 {
            self.inside = inside;
            self.wishes.push(Wish::Inside(inside));
        }
    }

    /// From 0 to 1: how far the country is to come forward, because nothing else is going on.
    pub fn calm(&mut self, calm: f32) {
        if (calm - self.calm).abs() > 0.01 || (calm != self.calm && (calm == 0.0 || calm == 1.0)) {
            self.calm = calm;
            self.wishes.push(Wish::Calm(calm));
        }
    }

    /// `drift` is the speed that the listener rides along with. Swinging the camera round makes no wind.
    pub fn listen(&mut self, eye: DVec3, forward: Vec3, drift: Vec3) {
        (self.eye, self.forward, self.drift) = (eye, forward.normalize_or(Vec3::Z), drift);
        self.right = self.forward.cross(Vec3::Y).normalize_or(Vec3::X);
    }

    /// How much higher or lower something moving sounds from here. Both ends count.
    pub fn doppler(&self, at: DVec3, velocity: Vec3) -> f32 {
        let to = (at - self.eye).as_vec3();
        let away = to.dot(velocity - self.drift) / to.length().max(1.0);
        SPEED_OF_SOUND / (SPEED_OF_SOUND + away.clamp(-60.0, 60.0))
    }

    /// Decibels that the engine of the player's truck gains above its low notes.
    pub fn brighten(&mut self, decibels: f32) {
        self.wishes.push(Wish::Shelf(decibels));
    }

    fn place(&self, spot: &Spot, at: DVec3, hidden: f32) -> Place {
        let to = (at - self.eye).as_vec3();
        let far = to.length();
        let hidden = hidden.clamp(0.0, 1.0);
        // Close by, a sound is all around rather than to one side.
        let clear = far / (far + 2.5);
        let toward = to / far.max(0.01) * clear;
        let (side, ahead) = (toward.dot(self.right), toward.dot(self.forward));
        let gain = spot.near / spot.near.max(far) * 1.35;
        // Air soaks up high notes, hills far more of them, and ears face forwards.
        let air = 19000.0 / (1.0 + far / 55.0) * 0.07f32.powf(hidden) * (1.0 + 0.4 * ahead.min(0.0));
        Place {
            ears: [-0.88, 0.88].map(|ear| gain * (0.5 * (1.0 + ear * side)).sqrt()),
            air: air.max(260.0),
            wet: spot.wet * (spot.near / spot.near.max(far)).powf(0.75) * (1.0 - 0.4 * hidden),
        }
    }

    /// `hidden` runs from 0 in plain sight to 1 behind a hill.
    pub fn spot(&mut self, bus: Bus, near: f32, wet: f32, at: DVec3, hidden: f32) -> Option<Spot> {
        let k = Self::free(&self.strips, self.frames())?;
        let spot = Spot { strip: Strip(k as u8), near, wet };
        if !self.wishes.push(Wish::Open(k as u8, bus, self.place(&spot, at, hidden))) {
            return None;
        }
        self.strips[k] = u64::MAX;
        Some(spot)
    }

    pub fn shift(&mut self, spot: &Spot, at: DVec3, hidden: f32) {
        self.wishes.push(Wish::Move(spot.strip.0, self.place(spot, at, hidden)));
    }

    /// Gives a place back once what is still heard there has faded, which takes `seconds`.
    pub fn leave(&mut self, spot: Spot, seconds: f32) {
        self.strips[spot.strip.0 as usize] = self.after(seconds);
    }

    fn start(&mut self, strip: Strip, source: Source, hit: Hit, until: u64) -> Option<Held> {
        let k = Self::free(&self.voices, self.frames())?;
        let share = self.luck();
        if !self.wishes.push(Wish::Start { voice: k as u8, strip: strip.0, source, share, gain: hit.gain, rate: hit.rate, delay: hit.delay }) {
            return None;
        }
        self.voices[k] = until;
        Some(Held { voice: k as u8, gain: hit.gain, rate: hit.rate })
    }

    /// Starts a loop in silence, at any place in it, so that two of the same never line up.
    pub fn looped(&mut self, sound: impl Into<SoundId>, strip: Strip) -> Option<Held> {
        self.start(strip, Source::Loop(sound.into()), Hit::new(0.0, 1.0), u64::MAX)
    }

    pub fn tone(&mut self, wave: Wave, strip: Strip) -> Option<Held> {
        self.start(strip, Source::Tone(wave), Hit::new(0.0, 200.0), u64::MAX)
    }

    pub fn engine(&mut self, engine: EngineName, strip: Strip, rpm: f32) -> Option<Held> {
        self.start(strip, Source::Engine(engine), Hit::new(1.0, rpm), u64::MAX)
    }

    /// Changes too small to hear are not worth a word.
    pub fn set(&mut self, held: &mut Held, gain: f32, rate: f32, seconds: f32) {
        let louder = (gain - held.gain).abs() > 0.002 + held.gain * 0.01 || (gain == 0.0 && held.gain != 0.0);
        let faster = gain > 0.0 && (rate - held.rate).abs() > 0.003 * held.rate.abs().max(0.1);
        if louder || faster {
            (held.gain, held.rate) = (gain, rate);
            self.wishes.push(Wish::Set { voice: held.voice, gain, rate, seconds });
        }
    }

    /// `load` runs from 0, on the overrun, to 1. `pitch` shifts everything, for an engine that comes closer or moves away.
    pub fn rev(&mut self, held: &Held, rpm: f32, load: f32, gain: f32, pitch: f32, seconds: f32) {
        self.wishes.push(Wish::Rev { voice: held.voice, rpm, load, gain, pitch, seconds });
    }

    pub fn stop(&mut self, held: Held, seconds: f32) {
        self.voices[held.voice as usize] = self.after(seconds * 4.0);
        self.wishes.push(Wish::Stop { voice: held.voice, seconds });
    }

    pub fn once(&mut self, sound: impl Into<SoundId>, strip: Strip, hit: Hit) {
        let sound = sound.into();
        let until = self.after(self.lasts(sound, hit));
        self.start(strip, Source::Once(sound), hit, until);
    }

    /// Plays a sound once that may be cut short. It must not be stopped any more once it has ended by itself.
    pub fn once_held(&mut self, sound: impl Into<SoundId>, strip: Strip, hit: Hit) -> Option<Held> {
        let sound = sound.into();
        let until = self.after(self.lasts(sound, hit));
        self.start(strip, Source::Once(sound), hit, until)
    }

    fn lasts(&self, sound: SoundId, hit: Hit) -> f32 {
        self.library.get(sound).seconds() as f32 / hit.rate + hit.delay
    }

    /// Plays a sound once at a place, with its own echo.
    pub fn once_at(&mut self, sound: impl Into<SoundId>, bus: Bus, at: DVec3, near: f32, hit: Hit, wet: f32, hidden: f32) {
        let sound = sound.into();
        let Some(spot) = self.spot(bus, near, wet, at, hidden) else { return };
        self.once(sound, spot.strip, hit);
        self.leave(spot, self.lasts(sound, hit) + 0.3);
    }

    /// Presses a horn somewhere, a number of times.
    pub fn toot(&mut self, sound: impl Into<SoundId>, at: DVec3, near: f32, gain: f32, times: u8, seconds: f32, hidden: f32) {
        let Some(spot) = self.spot(Bus::World, near, 0.7, at, hidden) else { return };
        let long = f32::from(times) * (seconds + 0.13) + 0.3;
        let until = self.after(long);
        if let Some(horn) = self.start(spot.strip, Source::Loop(sound.into()), Hit::new(0.0, 1.0), until) {
            self.wishes.push(Wish::Toot { voice: horn.voice, gain, times, seconds });
        }
        self.leave(spot, long);
    }
}
