//! Keys and mouse, sampled once per simulation tick. Keys act like a progressive steering wheel before the physical rack.
use crate::fly::Wish;
use glam::Vec3;
use sim::ControlInput;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Camera,
    Fly,
    Diagnostics,
    Ready,
    Tow,
    Release,
    Range,
    Fullscreen,
    Picture,
    /// The key in the dashboard, which starts and stops the engine.
    Engine,
    Headlamps,
    HighBeam,
    Left,
    Right,
    Hazard,
}

const RECOVER_TICKS: u32 = 120;

fn action_of(key: KeyCode) -> Option<Action> {
    Some(match key {
        KeyCode::KeyC => Action::Camera,
        KeyCode::KeyF => Action::Fly,
        KeyCode::KeyZ => Action::Range,
        KeyCode::F3 => Action::Diagnostics,
        KeyCode::Enter => Action::Ready,
        KeyCode::KeyG => Action::Tow,
        KeyCode::KeyX => Action::Release,
        KeyCode::F11 => Action::Fullscreen,
        KeyCode::F12 => Action::Picture,
        KeyCode::KeyE => Action::Engine,
        KeyCode::KeyL => Action::Headlamps,
        KeyCode::KeyK => Action::HighBeam,
        KeyCode::Comma => Action::Left,
        KeyCode::Period => Action::Right,
        KeyCode::Slash => Action::Hazard,
        _ => return None,
    })
}

fn drives(key: KeyCode) -> bool {
    use KeyCode::*;
    matches!(
        key,
        KeyW | KeyA
            | KeyS
            | KeyD
            | KeyR
            | KeyT
            | Space
            | ArrowUp
            | ArrowDown
            | ArrowLeft
            | ArrowRight
    )
}

#[derive(Default)]
pub struct Input {
    held: HashSet<KeyCode>,
    recover_ticks: u32,
    wheel: f64,
    pub low_range: bool,
    /// The keys move the free camera, and the truck stands with its brake on.
    pub flying: bool,
    /// True once the player has driven, which dismisses the card with the keys.
    pub used: bool,
}

impl Input {
    /// Returns what the key asks for, if it is not for driving.
    pub fn press(&mut self, key: KeyCode, repeat: bool) -> Option<Action> {
        if self.flying && matches!(key, KeyCode::KeyQ | KeyCode::KeyE | KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.held.insert(key);
            return None;
        }
        if drives(key) {
            self.held.insert(key);
            self.used |= key != KeyCode::KeyT && !self.flying;
            return None;
        }
        let action = action_of(key).filter(|_| !repeat);
        if action == Some(Action::Range) {
            self.low_range = !self.low_range;
        }
        action
    }

    pub fn release(&mut self, key: KeyCode) {
        self.held.remove(&key);
    }

    /// Nothing is held any more, after the window lost its keyboard or a menu opened.
    pub fn clear(&mut self) {
        self.held.clear();
        self.wheel = 0.;
        self.recover_ticks = 0;
    }

    fn on(&self, a: KeyCode, b: KeyCode) -> f64 {
        f64::from(self.held.contains(&a) || self.held.contains(&b))
    }

    /// Where the free camera should go within `dt` seconds.
    pub fn wish(&self, dt: f32) -> Wish {
        use KeyCode::*;
        let axis = |a: KeyCode, b: KeyCode| f32::from(self.held.contains(&a)) - f32::from(self.held.contains(&b));
        Wish {
            go: Vec3::new(axis(KeyD, KeyA), axis(KeyE, KeyQ), axis(KeyW, KeyS)),
            yaw: axis(ArrowRight, ArrowLeft) * dt * 1.3,
            pitch: axis(ArrowUp, ArrowDown) * dt * 1.1,
            boost: self.held.contains(&ShiftLeft) || self.held.contains(&ShiftRight),
        }
    }

    /// One fixed physics tick. Light taps make small corrections. A sustained
    /// press still reaches full lock, including on a tight uphill switchback.
    pub fn drive_tick(&mut self, speed: f32, recover: bool) -> ControlInput {
        let mut c = self.sample();
        if self.flying || recover {
            self.wheel = 0.;
            c.steer = 0.;
            return c;
        }
        let pace = (f64::from(speed.abs()) / 20.).min(1.);
        let returning = self.wheel * c.steer < 0. || c.steer == 0.;
        let seconds = if returning { 0.20 } else { 0.53 + 0.16 * pace };
        let step = sim::clock::STEP_SECONDS / seconds;
        let target = if returning { 0. } else { c.steer };
        self.wheel += (target - self.wheel).clamp(-step, step);
        let fine = 0.36 + 0.27 * pace;
        c.steer = self.wheel * (1. - fine + fine * self.wheel.abs());
        c
    }

    fn sample(&self) -> ControlInput {
        if self.flying {
            return ControlInput { throttle: 0., brake: 0., steer: 0., handbrake: true, low_range: self.low_range };
        }
        ControlInput {
            throttle: self.on(KeyCode::KeyW, KeyCode::ArrowUp),
            brake: self.on(KeyCode::KeyS, KeyCode::ArrowDown),
            steer: self.on(KeyCode::KeyA, KeyCode::ArrowLeft)
                - self.on(KeyCode::KeyD, KeyCode::ArrowRight),
            handbrake: self.handbrake(),
            low_range: self.low_range,
        }
    }

    /// Whether a pedal is pressed that would move the truck.
    pub fn pedal(&self) -> bool {
        !self.flying && self.on(KeyCode::KeyW, KeyCode::ArrowUp) > 0.
    }

    /// Whether either pedal is down, to go ahead or back.
    pub fn sets_off(&self) -> bool {
        !self.flying && self.on(KeyCode::KeyW, KeyCode::ArrowUp) + self.on(KeyCode::KeyS, KeyCode::ArrowDown) > 0.
    }

    pub fn horn(&self) -> bool {
        self.held.contains(&KeyCode::KeyT)
    }

    pub fn handbrake(&self) -> bool {
        self.held.contains(&KeyCode::Space)
    }

    /// Call once per tick. Returns true on the tick that R has been held for two seconds.
    pub fn tick_recovery(&mut self) -> bool {
        if self.flying || !self.held.contains(&KeyCode::KeyR) {
            self.recover_ticks = 0;
            return false;
        }
        // Counting past the threshold means one hold triggers exactly one recovery.
        self.recover_ticks += 1;
        self.recover_ticks == RECOVER_TICKS
    }

    /// 0 to 1 while R is held.
    #[allow(dead_code, reason = "shown by the instruments, which come later")]
    pub fn recover_progress(&self) -> f32 {
        if self.recover_ticks > RECOVER_TICKS {
            0.
        } else {
            self.recover_ticks as f32 / RECOVER_TICKS as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_controls() {
        let mut i = Input::default();
        assert_eq!(i.press(KeyCode::KeyW, false), None);
        i.press(KeyCode::ArrowLeft, false);
        let c = i.sample();
        assert_eq!((c.throttle, c.brake, c.steer), (1., 0., 1.));
        i.press(KeyCode::KeyD, false);
        assert_eq!(i.sample().steer, 0.);
        i.clear();
        assert_eq!(i.sample().throttle, 0.);
        assert!(i.used);
    }

    #[test]
    fn the_truck_waits_while_the_camera_flies() {
        let mut i = Input::default();
        assert_eq!(i.press(KeyCode::KeyF, false), Some(Action::Fly));
        i.flying = true;
        i.press(KeyCode::KeyW, false);
        i.press(KeyCode::KeyQ, false);
        let (c, w) = (i.sample(), i.wish(0.1));
        assert!(c.throttle == 0. && c.handbrake && !i.used);
        assert_eq!(w.go, Vec3::new(0., -1., 1.));
        // E climbs instead of stopping the engine.
        assert_eq!(i.press(KeyCode::KeyE, false), None);
        i.flying = false;
        assert_eq!(i.press(KeyCode::KeyE, false), Some(Action::Engine));
    }

    #[test]
    fn steering_builds_releases_and_reverses_without_a_snap() {
        for speed in [0., 20., -4.] {
            let mut i = Input::default();
            i.press(KeyCode::KeyA, false);
            let mut last = 0.;
            for tick in 1..=45 {
                let steer = i.drive_tick(speed, false).steer;
                assert!((last..=last + 0.05).contains(&steer));
                if tick == 6 { assert!(steer > 0.05 && steer < if speed == 20. { 0.08 } else { 0.15 }); }
                last = steer;
            }
            assert_eq!(last, 1.);
            i.release(KeyCode::KeyA);
            i.press(KeyCode::ArrowRight, false);
            assert!(i.drive_tick(speed, false).steer > 0.8);
            for _ in 0..15 { i.drive_tick(speed, false); }
            assert!(i.drive_tick(speed, false).steer < 0.);
            i.release(KeyCode::ArrowRight);
            for _ in 0..12 { i.drive_tick(speed, false); }
            assert_eq!(i.drive_tick(speed, false).steer, 0.);
            i.press(KeyCode::KeyD, false);
            i.drive_tick(speed, false);
            assert_eq!(i.drive_tick(speed, true).steer, 0.);
            i.clear();
            assert_eq!(i.drive_tick(speed, false).steer, 0.);
        }
    }

    #[test]
    fn a_hold_recovers_once() {
        let mut i = Input::default();
        i.press(KeyCode::KeyR, false);
        let fired = (0..400).filter(|_| i.tick_recovery()).count();
        assert_eq!(fired, 1);
        i.release(KeyCode::KeyR);
        assert!(!i.tick_recovery() && i.recover_progress() == 0.);
    }

    #[test]
    fn held_keys_do_not_repeat_actions() {
        let mut i = Input::default();
        assert_eq!(i.press(KeyCode::KeyZ, false), Some(Action::Range));
        assert_eq!(i.press(KeyCode::KeyZ, true), None);
        assert!(i.low_range);
    }
}
