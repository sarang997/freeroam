//! Finished sounds, ready to play.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use super::bank::{EngineName, Name, Sound, SoundId, COUNT};
use super::dsp::rms;
use super::strikes;

/// Samples before the first and after the last that repeat the other end, so that a player may look past either.
pub(crate) const BEFORE: usize = 1;
const AFTER: usize = 3;
/// Samples a second in the echoes.
pub(crate) const ECHO_RATE: f64 = 22050.0;

/// One sound on the shelf. Sixteen bits are plenty: their noise lies far below the quietest thing in the game.
pub struct Sample {
    data: Box<[i16]>,
    pub rate: u32,
    pub looped: bool,
    pub rpm: f64,
    /// Average level, for telling how loud something ought to be.
    pub loud: f64,
}

impl Sample {
    fn new(sound: &Sound) -> Self {
        let s = &sound.samples;
        let end = |i: usize| if sound.looped { s[i % s.len()] } else { 0.0 };
        let row = std::iter::once(end(s.len() - 1)).chain(s.iter().copied()).chain((0..AFTER).map(end));
        Self { data: row.map(|v| (v * 32767.0).round() as i16).collect(), rate: sound.rate, looped: sound.looped, rpm: sound.rpm.unwrap_or(1000.0), loud: rms(s) }
    }

    /// Samples in the sound itself.
    pub fn len(&self) -> usize {
        self.data.len() - BEFORE - AFTER
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn seconds(&self) -> f64 {
        self.len() as f64 / f64::from(self.rate)
    }

    /// The sound with one more sample before it and a few after it.
    pub(crate) fn data(&self) -> &[i16] {
        &self.data
    }
}

/// An echo as the left and the right ear hear it.
pub(crate) type Echo = [Vec<f32>; 2];

pub struct Library {
    sounds: Box<[Sample]>,
    pub(crate) valley: Echo,
    pub(crate) tunnel: Echo,
    /// How long it took to make.
    pub took: Duration,
}

/// Something that a worker has finished.
enum Made {
    Sound(usize, Sample),
    Valley(Echo),
    Tunnel(Echo),
}

/// The slowest sounds go first, so that no worker is left alone with a long one at the end.
const SLOW: [Name; 13] = [
    Name::Creek, Name::Flute, Name::Bazaar, Name::BigRiver, Name::PineWind, Name::WaterSplash, Name::HornLorry, Name::TownMurmur, Name::Gale, Name::PrayerFlags, Name::GravelRoar, Name::NightInsects, Name::MudSquelch,
];

impl Library {
    /// Makes every sound on all processors at once.
    pub fn make() -> Self {
        let began = Instant::now();
        let mut order: Vec<usize> = SLOW.iter().map(|&name| SoundId::from(name).0 as usize).collect();
        // The two echoes stand behind the last sound.
        order.extend([COUNT, COUNT + 1]);
        order.extend((0..EngineName::Truck.spec().speeds.len()).flat_map(|k| [EngineName::Truck.at(0, k).0 as usize, EngineName::Truck.at(1, k).0 as usize]));
        let mut listed = vec![false; COUNT + 2];
        for &k in &order {
            listed[k] = true;
        }
        order.extend((0..COUNT).filter(|&k| !listed[k]));

        let next = AtomicUsize::new(0);
        let (done, ready) = mpsc::channel();
        let mut sounds: Vec<Option<Sample>> = (0..COUNT).map(|_| None).collect();
        let (mut valley, mut tunnel) = (Echo::default(), Echo::default());
        std::thread::scope(|scope| {
            for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
                let (done, next, order) = (done.clone(), &next, &order);
                scope.spawn(move || {
                    while let Some(&k) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let made = if k < COUNT {
                            Made::Sound(k, Sample::new(&SoundId(k as u16).bake()))
                        } else if k == COUNT {
                            Made::Valley(strikes::valley_echo(ECHO_RATE))
                        } else {
                            Made::Tunnel(strikes::tunnel_echo(ECHO_RATE))
                        };
                        // The other end only goes away with this very function.
                        let _ = done.send(made);
                    }
                });
            }
            drop(done);
            for made in ready {
                match made {
                    Made::Sound(k, sample) => sounds[k] = Some(sample),
                    Made::Valley(echo) => valley = echo,
                    Made::Tunnel(echo) => tunnel = echo,
                }
            }
        });
        let sounds = sounds.into_iter().map(|s| s.expect("every sound is on the list")).collect();
        Self { sounds, valley, tunnel, took: began.elapsed() }
    }

    /// Makes them on a thread of its own and hands them over when they are ready.
    pub fn begin() -> mpsc::Receiver<Arc<Self>> {
        let (done, ready) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(Arc::new(Self::make()));
        });
        ready
    }

    pub fn get(&self, id: impl Into<SoundId>) -> &Sample {
        &self.sounds[id.into().0 as usize]
    }

    /// Memory that the sounds take, in bytes.
    pub fn bytes(&self) -> usize {
        self.sounds.iter().map(|s| s.data.len() * 2).sum::<usize>() + [&self.valley, &self.tunnel].into_iter().flatten().map(|ear| ear.len() * 4).sum::<usize>()
    }
}
