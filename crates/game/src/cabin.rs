//! What the driver works besides the pedals and the wheel: the key, the lamps and the indicators.
use crate::input::Action;

/// Seconds that the starter turns before the engine catches. The sound of it was made to match.
const CRANKING: f32 = audio::cabin::CRANKING as f32;
/// Seconds in which an engine that is switched off runs down.
pub const RUN_DOWN: f32 = 0.6;
/// Blinks each second, and the share of each during which the lamps are lit.
const BLINKS: f32 = 1.45;
const LIT: f32 = 0.52;
/// Radians that the truck has to turn before straight wheels put the indicator out, and what counts as straight.
const TURNED: f32 = 0.45;
const STRAIGHT: f32 = 0.12;
/// Seconds that the lamps stay on by themselves after the engine has stopped.
const LINGER: f32 = 4.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Off,
    Cranking,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Left,
    Right,
    Both,
}

/// How strongly everything shines, from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shining {
    pub low: f32,
    pub high: f32,
    /// The indicators on the left and right.
    pub amber: [f32; 2],
}

pub struct Cabin {
    pub engine: Engine,
    /// Seconds since the engine was last started or stopped, or since it began to be cranked.
    pub since: f32,
    /// 1 for an engine that has been running for a while.
    pub heat: f32,
    /// How far the country has come forward since the engine stopped, from 0 to 1.
    pub calm: f32,
    /// What the hands have set the headlamps to. Without it they follow the daylight and the engine.
    switched: Option<bool>,
    dark: bool,
    pub high: bool,
    pub signal: Option<Signal>,
    blink: f32,
    turned: f32,
    heading: Option<f32>,
    /// Goes up with every switch that is worked, for the ears.
    pub clicks: u32,
    shining: Shining,
    /// Seconds since a pedal was pressed in vain.
    pub asked: f32,
}

impl Default for Cabin {
    fn default() -> Self {
        Self {
            engine: Engine::Running, since: 60., heat: 1., calm: 0., switched: None, dark: false, high: false, signal: None, blink: 0., turned: 0., heading: None, clicks: 0, shining: Shining::default(),
            asked: 60.,
        }
    }
}

impl Cabin {
    /// Works a switch. Returns false for a key that is not one.
    pub fn work(&mut self, action: Action) -> bool {
        match action {
            Action::Engine => {
                self.engine = if self.engine == Engine::Off { Engine::Cranking } else { Engine::Off };
                self.since = 0.;
            }
            Action::Headlamps => self.switched = Some(!self.lamps_on()),
            Action::HighBeam => {
                self.high = !(self.high && self.lamps_on());
                if self.high {
                    self.switched = Some(true);
                }
            }
            Action::Left => self.point(Signal::Left),
            Action::Right => self.point(Signal::Right),
            Action::Hazard => self.point(Signal::Both),
            _ => return false,
        }
        self.clicks += 1;
        true
    }

    fn point(&mut self, to: Signal) {
        self.signal = if self.signal == Some(to) { None } else { Some(to) };
        (self.blink, self.turned) = (0., 0.);
    }

    pub fn running(&self) -> bool {
        self.engine == Engine::Running
    }

    pub fn lamps_on(&self) -> bool {
        // An engine that has stopped takes the lamps with it after a moment, unless somebody wants them.
        self.switched.unwrap_or(self.dark && (self.engine != Engine::Off || self.since < LINGER))
    }

    /// Whether the indicators are lit at this moment.
    pub fn lit(&self) -> bool {
        self.signal.is_some() && self.blink < LIT
    }

    pub fn shining(&self) -> Shining {
        self.shining
    }

    /// Radians that the body rocks to one side while the engine is started or stopped.
    pub fn rock(&self) -> f32 {
        let t = self.since;
        match self.engine {
            Engine::Cranking => 0.0016 * (t * 59.).sin() * (t * 8.).min(1.),
            Engine::Running => 0.009 * (-t * 5.).exp() * (t * 47.).sin(),
            Engine::Off => 0.008 * (t * 12.).min(1.) * (-(t - 0.25).max(0.) * 5.).exp() * (t * 34.).sin(),
        }
    }

    /// `dark` is whether anybody would drive with lamps now, `heading` the way the nose points in radians, more to the left.
    /// `steer` runs from 1 on the left to -1, and `pedal` tells that somebody wants to go.
    pub fn update(&mut self, dt: f32, dark: bool, heading: f32, steer: f32, pedal: bool) {
        self.since += dt;
        if self.engine == Engine::Cranking && self.since >= CRANKING {
            (self.engine, self.since) = (Engine::Running, 0.);
        }
        self.asked = if pedal && self.engine == Engine::Off { 0. } else { self.asked + dt };
        let off = self.engine == Engine::Off;
        self.heat = (self.heat + if off { -dt / 110. } else { dt / 45. }).clamp(0., 1.);
        self.calm = (self.calm + if off { dt / 3.5 } else { -dt / 0.9 }).clamp(0., 1.);
        if dark != self.dark {
            // Dusk and dawn undo what was set by hand.
            (self.dark, self.switched) = (dark, None);
        }

        let turn = self.heading.replace(heading).map_or(0., |before| {
            let by = heading - before;
            by.sin().atan2(by.cos())
        });
        if let Some(signal) = self.signal {
            self.blink = (self.blink + dt * BLINKS) % 1.;
            self.turned += match signal {
                Signal::Left => turn,
                Signal::Right => -turn,
                Signal::Both => 0.,
            };
            if self.turned > TURNED && steer.abs() < STRAIGHT {
                self.signal = None;
                self.clicks += 1;
            }
        }

        // Filaments take a moment to glow and to go dark.
        let ease = |v: &mut f32, to: f32, up: f32, down: f32| *v += (to - *v) * (1. - (-dt * if to > *v { up } else { down }).exp());
        let (on, lit, signal) = (self.lamps_on(), self.lit(), self.signal);
        let s = &mut self.shining;
        ease(&mut s.low, f32::from(on), 16., 11.);
        ease(&mut s.high, f32::from(on && self.high), 16., 11.);
        for (amber, side) in s.amber.iter_mut().zip([Signal::Left, Signal::Right]) {
            ease(amber, f32::from(lit && signal.is_some_and(|s| s == side || s == Signal::Both)), 30., 20.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(c: &mut Cabin, seconds: f32, dark: bool) {
        for _ in 0..(seconds * 60.) as usize {
            c.update(1. / 60., dark, 0., 0., false);
        }
    }

    #[test]
    fn the_key_cranks_and_then_the_engine_runs() {
        let mut c = Cabin::default();
        c.work(Action::Engine);
        assert_eq!(c.engine, Engine::Off);
        pass(&mut c, 5., false);
        assert!(c.calm == 1. && c.rock().abs() < 1e-4);
        c.work(Action::Engine);
        assert_eq!(c.engine, Engine::Cranking);
        assert!(!c.running());
        pass(&mut c, 1., false);
        assert!(c.running());
        pass(&mut c, 2., false);
        assert_eq!(c.calm, 0.);
    }

    #[test]
    fn lamps_follow_the_night_until_somebody_sets_them() {
        let mut c = Cabin::default();
        pass(&mut c, 1., false);
        assert!(!c.lamps_on());
        pass(&mut c, 1., true);
        assert!(c.lamps_on() && c.shining().low > 0.99 && c.shining().high < 0.01);
        c.work(Action::HighBeam);
        pass(&mut c, 1., true);
        assert!(c.shining().high > 0.99);
        c.work(Action::Headlamps);
        pass(&mut c, 1., true);
        assert!(!c.lamps_on() && c.shining().high < 0.01);
        // High beam brings them back on, and morning puts them out.
        c.work(Action::HighBeam);
        assert!(c.lamps_on() && c.high);
        pass(&mut c, 1., false);
        assert!(!c.lamps_on());
    }

    #[test]
    fn a_parked_truck_goes_dark_by_itself_unless_its_lamps_were_set() {
        let mut c = Cabin::default();
        pass(&mut c, 1., true);
        c.work(Action::Engine);
        pass(&mut c, 2., true);
        assert!(c.lamps_on());
        pass(&mut c, 4., true);
        assert!(!c.lamps_on());
        c.work(Action::Headlamps);
        pass(&mut c, 9., true);
        assert!(c.lamps_on());
    }

    #[test]
    fn indicators_blink_and_go_out_after_the_turn() {
        let mut c = Cabin::default();
        c.work(Action::Left);
        let mut edges = 0;
        let mut was = c.lit();
        for _ in 0..240 {
            c.update(1. / 60., false, 0., 0., false);
            edges += usize::from(was != c.lit());
            was = c.lit();
        }
        assert!((10..=12).contains(&edges), "{edges} edges in four seconds");
        assert!(c.shining().amber[1] == 0.);
        // Round the bend with the wheel held over, and straight again.
        for k in 0..60 {
            c.update(1. / 60., false, k as f32 * 0.02, 0.6, false);
        }
        assert_eq!(c.signal, Some(Signal::Left));
        c.update(1. / 60., false, 1.2, 0., false);
        assert_eq!(c.signal, None);
        // The hazard lamps stay on, whatever the truck does.
        c.work(Action::Hazard);
        for k in 0..200 {
            c.update(1. / 60., false, k as f32 * 0.02, 0., false);
        }
        assert_eq!(c.signal, Some(Signal::Both));
    }
}
