//! The keys, and what they do.

pub type Control = (&'static str, &'static str);

/// Keys that work on every map.
pub const DRIVING: [Control; 10] = [
    ("W S", "Throttle, brake and reverse"),
    ("A D", "Steer"),
    ("Space", "Handbrake"),
    ("L", "Low range"),
    ("Mouse", "Click, then look around"),
    ("Wheel", "Zoom"),
    ("C", "Camera distance"),
    ("R", "Hold to recover"),
    ("H M", "Horn, sound on or off"),
    ("Esc", "Menu"),
];

/// Keys that only journeys have.
pub const TRAVELLING: [Control; 1] = [("N V", "Route map, small map")];

/// Keys that only shared drives and timed runs have.
pub const TOGETHER: [Control; 2] = [("G X", "Ask for a winch, let go"), ("Enter", "Start a timed run")];

pub const LOOKING: [Control; 1] = [("F3", "Measurements")];
