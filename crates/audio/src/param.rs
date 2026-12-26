//! Controls that move smoothly, and the ring that carries wishes to the audio thread.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Frames that are worked out in one go. New wishes are looked at between two of these, about 750 times a second.
pub const QUANTUM: usize = 64;
pub type Block = [f32; QUANTUM];
pub const SILENCE: Block = [0.0; QUANTUM];

/// A level, a pitch or a place that never jumps. It covers the same share of what is left in every sample, just as
/// `setTargetAtTime` does in a browser.
#[derive(Clone, Copy, Debug)]
pub struct Param {
    target: f32,
    /// How far it still is from there.
    off: f32,
    /// Share of the way that is left after one sample, and after four.
    keep: f32,
    keep4: f32,
    /// So close that it may as well be there.
    near: f32,
}

impl Param {
    /// `near` is a step too small to be noticed.
    pub fn new(value: f32, near: f32) -> Self {
        Self { target: value, off: 0.0, keep: 0.0, keep4: 0.0, near }
    }

    /// Nothing, now and until told otherwise.
    pub const fn still() -> Self {
        Self { target: 0.0, off: 0.0, keep: 0.0, keep4: 0.0, near: 1e-6 }
    }

    pub fn level(value: f32) -> Self {
        Self::new(value, 1e-6)
    }

    pub fn value(&self) -> f32 {
        self.target + self.off
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn settled(&self) -> bool {
        self.off == 0.0
    }

    /// True when it is at nothing and wants to stay there.
    pub fn silent(&self) -> bool {
        self.target == 0.0 && self.off == 0.0
    }

    pub fn jump(&mut self, value: f32) {
        self.target = value;
        self.off = 0.0;
    }

    /// Sets out for another value, and gets most of the way there in `frames`.
    pub fn ease(&mut self, target: f32, frames: f32) {
        if frames <= 0.0 {
            return self.jump(target);
        }
        self.off = self.value() - target;
        self.target = target;
        self.keep = (-1.0 / frames).exp();
        self.keep4 = (-4.0 / frames).exp();
        self.rest();
    }

    fn rest(&mut self) {
        if self.off.abs() < self.near {
            self.off = 0.0;
        }
    }

    /// Writes down its value for every sample to come.
    pub fn run(&mut self, out: &mut [f32]) {
        if self.off == 0.0 {
            return out.fill(self.target);
        }
        let k = self.keep;
        let mut lanes = [self.off, self.off * k, self.off * k * k, self.off * k * k * k];
        let mut parts = out.chunks_exact_mut(4);
        for part in &mut parts {
            for n in 0..4 {
                part[n] = self.target + lanes[n];
                lanes[n] *= self.keep4;
            }
        }
        let mut off = lanes[0];
        for v in parts.into_remainder() {
            *v = self.target + off;
            off *= k;
        }
        self.off = off;
        self.rest();
    }

    /// Lets a whole quantum pass without looking.
    pub fn skip(&mut self) {
        if self.off != 0.0 {
            self.off *= self.keep4.powi(QUANTUM as i32 / 4);
            self.rest();
        }
    }
}

/// A ring with one writer and one reader, neither of which ever waits. What the writer puts in is only seen once it is
/// published, so the reader never finds half of what belongs together.
struct Ring<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    read: AtomicUsize,
    written: AtomicUsize,
}

// SAFETY: a slot is touched by the writer only until `written` passes it, and by the reader only from then until `read`
// passes it. Both counters are stored with release and loaded with acquire, so the two never meet in one slot.
unsafe impl<T: Copy + Send> Sync for Ring<T> {}
// SAFETY: as above, and the contents may be sent.
unsafe impl<T: Copy + Send> Send for Ring<T> {}

pub struct Writer<T> {
    ring: Arc<Ring<T>>,
    /// How far it has written, published or not.
    next: usize,
}

pub struct Reader<T> {
    ring: Arc<Ring<T>>,
}

/// `size` has to be a power of two.
pub fn ring<T: Copy + Send>(size: usize) -> (Writer<T>, Reader<T>) {
    assert!(size.is_power_of_two());
    let ring = Arc::new(Ring { slots: (0..size).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect(), read: AtomicUsize::new(0), written: AtomicUsize::new(0) });
    (Writer { ring: ring.clone(), next: 0 }, Reader { ring })
}

impl<T: Copy + Send> Writer<T> {
    /// False if there is no room.
    pub fn push(&mut self, value: T) -> bool {
        let size = self.ring.slots.len();
        if self.next.wrapping_sub(self.ring.read.load(Ordering::Acquire)) == size {
            return false;
        }
        // SAFETY: the reader has left this slot, and will not come back before `written` has passed it.
        unsafe { (*self.ring.slots[self.next & (size - 1)].get()).write(value) };
        self.next = self.next.wrapping_add(1);
        true
    }

    /// Lets the reader see everything so far.
    pub fn publish(&mut self) {
        self.ring.written.store(self.next, Ordering::Release);
    }

    /// Forgets what has not been published yet.
    #[cfg(test)]
    pub fn withdraw(&mut self) {
        self.next = self.ring.written.load(Ordering::Relaxed);
    }

    /// True when the reader has seen everything that was published.
    #[cfg(test)]
    pub fn drained(&self) -> bool {
        self.ring.read.load(Ordering::Acquire) == self.ring.written.load(Ordering::Relaxed)
    }
}

impl<T: Copy + Send> Reader<T> {
    pub fn pop(&mut self) -> Option<T> {
        let read = self.ring.read.load(Ordering::Relaxed);
        if read == self.ring.written.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: `written` has passed this slot, so it holds a value that the writer will not touch until `read` passes it.
        let value = unsafe { (*self.ring.slots[read & (self.ring.slots.len() - 1)].get()).assume_init_read() };
        self.ring.read.store(read.wrapping_add(1), Ordering::Release);
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_moves_as_it_does_in_a_browser() {
        let mut p = Param::level(0.25);
        let tau = 0.035 * 48000.0;
        p.ease(0.8, tau);
        let mut out = vec![0.0f32; 4001];
        let (a, b) = out.split_at_mut(1237);
        p.run(a);
        p.run(b);
        for (i, v) in out.iter().enumerate() {
            let wanted = 0.8 + (0.25 - 0.8) * (-(i as f32) / tau).exp();
            assert!((v - wanted).abs() < 2e-5, "sample {i}: {v} and {wanted}");
        }
    }

    #[test]
    fn skipping_gets_as_far_as_running() {
        let (mut a, mut b) = (Param::level(1.0), Param::level(1.0));
        a.ease(0.0, 500.0);
        b.ease(0.0, 500.0);
        for _ in 0..10 {
            a.run(&mut SILENCE.clone());
            b.skip();
        }
        assert!((a.value() - b.value()).abs() < 1e-5);
        for _ in 0..200 {
            b.skip();
        }
        assert!(b.silent(), "it arrives in the end");
    }

    #[test]
    fn the_ring_loses_nothing_and_shows_only_what_was_published() {
        let (mut writer, mut reader) = ring::<u32>(8);
        for i in 0..8 {
            assert!(writer.push(i));
        }
        assert!(!writer.push(8), "it is full");
        assert_eq!(reader.pop(), None, "nothing was published");
        writer.publish();
        assert_eq!(reader.pop(), Some(0));
        assert!(writer.push(8));
        writer.withdraw();
        assert_eq!((1..8).map(|_| reader.pop().unwrap()).collect::<Vec<_>>(), (1..8).collect::<Vec<_>>());
        assert_eq!(reader.pop(), None);
        assert!(writer.drained());

        let (mut writer, mut reader) = ring::<u64>(64);
        let sender = std::thread::spawn(move || {
            for i in 0..100_000u64 {
                while !writer.push(i) {
                    writer.publish();
                    std::thread::yield_now();
                }
                if i % 7 == 0 {
                    writer.publish();
                }
            }
            writer.publish();
        });
        for i in 0..100_000 {
            let got = loop {
                if let Some(v) = reader.pop() {
                    break v;
                }
                std::thread::yield_now();
            };
            assert_eq!(got, i);
        }
        sender.join().unwrap();
    }
}
