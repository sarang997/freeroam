//! Where the painted boards lie on a few large pages, and the workers that paint them.
use super::painter::{paint, size_of};
use crate::mesh::Picture;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use world::Sign;

/// Texels along each side of a page.
pub const PAGE: usize = 2048;
/// Texels around each picture that repeat its edge, so that smaller copies do not mix it with its neighbours.
pub const MARGIN: usize = 8;
/// Smaller copies that are made of each picture. Its place on the page is a whole number of texels in all of them.
pub const MIPS: usize = 5;

/// A place on a page, in texels, without its margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub page: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Slot {
    /// The same place from 0 to 1: left, top, right, bottom.
    pub fn uv(&self) -> [f32; 4] {
        [self.x, self.y, self.x + self.width, self.y + self.height].map(|v| v as f32 / PAGE as f32)
    }
}

/// One row of pictures of about the same height.
struct Shelf {
    page: u32,
    y: u32,
    height: u32,
    /// Free stretches as start and length, in order.
    free: Vec<[u32; 2]>,
}

/// Which parts of the pages are taken.
pub struct Atlas {
    pages: u32,
    shelves: Vec<Shelf>,
    /// Height that is used of each page.
    used: Vec<u32>,
}

impl Atlas {
    pub fn new(pages: u32) -> Self {
        Self { pages, shelves: vec![], used: vec![0; pages as usize] }
    }

    pub fn take(&mut self, width: usize, height: usize) -> Option<Slot> {
        let [w, h] = [width, height].map(|v| (v + MARGIN * 2) as u32);
        let fit = |s: &Shelf| s.height == h && s.free.iter().any(|f| f[1] >= w);
        let shelf = match self.shelves.iter().position(fit) {
            Some(k) => k,
            None => {
                let page = self.used.iter().position(|used| used + h <= PAGE as u32)?;
                self.shelves.push(Shelf { page: page as u32, y: self.used[page], height: h, free: vec![[0, PAGE as u32]] });
                self.used[page] += h;
                self.shelves.len() - 1
            }
        };
        let s = &mut self.shelves[shelf];
        let k = s.free.iter().position(|f| f[1] >= w)?;
        let x = s.free[k][0];
        s.free[k] = [x + w, s.free[k][1] - w];
        if s.free[k][1] == 0 {
            s.free.remove(k);
        }
        Some(Slot { page: s.page, x: x + MARGIN as u32, y: s.y + MARGIN as u32, width: width as u32, height: height as u32 })
    }

    pub fn give_back(&mut self, slot: Slot) {
        let (x, w) = (slot.x - MARGIN as u32, slot.width + MARGIN as u32 * 2);
        let Some(s) = self.shelves.iter_mut().find(|s| s.page == slot.page && s.y + MARGIN as u32 == slot.y) else { return };
        let k = s.free.partition_point(|f| f[0] < x);
        s.free.insert(k, [x, w]);
        if k + 1 < s.free.len() && s.free[k][0] + s.free[k][1] == s.free[k + 1][0] {
            s.free[k][1] += s.free[k + 1][1];
            s.free.remove(k + 1);
        }
        if k > 0 && s.free[k - 1][0] + s.free[k - 1][1] == s.free[k][0] {
            s.free[k - 1][1] += s.free[k][1];
            s.free.remove(k);
        }
    }

    pub fn pages(&self) -> u32 {
        self.pages
    }
}

/// A painted board, ready to be written to its page: the texels of each smaller copy, with their margin.
pub struct Fresh {
    pub key: u64,
    pub slot: Slot,
    pub mips: Vec<Vec<u8>>,
}

impl Fresh {
    /// Left, top, width and height in texels of the page, for one of the smaller copies.
    pub fn area(&self, mip: usize) -> [u32; 4] {
        let m = MARGIN as u32;
        [self.slot.x - m, self.slot.y - m, self.slot.width + m * 2, self.slot.height + m * 2].map(|v| v >> mip)
    }
}

struct Held {
    slot: Slot,
    ready: bool,
    seen: u64,
}

/// The boards that can be read right now. Workers paint them, and those that nobody has seen for longest make room.
pub struct Boards {
    atlas: Atlas,
    held: HashMap<u64, Held>,
    frame: u64,
    busy: usize,
    sender: Sender<Fresh>,
    receiver: Receiver<Fresh>,
}

/// Boards that are painted at the same time.
const BUSY: usize = 4;

impl Boards {
    pub fn new(pages: u32) -> Self {
        let (sender, receiver) = channel();
        Self { atlas: Atlas::new(pages), held: HashMap::new(), frame: 0, busy: 0, sender, receiver }
    }

    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// Where a board is painted, if it is. Marks it as seen.
    pub fn find(&mut self, key: u64) -> Option<Slot> {
        let held = self.held.get_mut(&key)?;
        held.seen = self.frame;
        held.ready.then_some(held.slot)
    }

    /// Whether there is any use in asking for another board now.
    pub fn idle(&self) -> bool {
        self.busy < BUSY
    }

    /// Has a board painted by a worker. Returns whether there was room for it. Ask for the largest ones first.
    pub fn ask(&mut self, key: u64, sign: &Arc<Sign>) -> bool {
        if self.held.contains_key(&key) {
            return true;
        }
        if !self.idle() {
            return false;
        }
        let Some(slot) = self.room(sign) else { return false };
        self.held.insert(key, Held { slot, ready: false, seen: self.frame });
        self.busy += 1;
        let (sign, sender) = (sign.clone(), self.sender.clone());
        rayon::spawn(move || {
            // Nobody listens any more once the game is closing.
            let _ = sender.send(Fresh { key, slot, mips: mips_of(&paint(&sign)) });
        });
        true
    }

    /// Paints a board at once, for places that are shown before anyone has moved.
    pub fn paint_now(&mut self, key: u64, sign: &Sign) -> Option<Fresh> {
        if self.held.contains_key(&key) {
            return None;
        }
        let slot = self.room(sign)?;
        self.held.insert(key, Held { slot, ready: true, seen: self.frame });
        Some(Fresh { key, slot, mips: mips_of(&paint(sign)) })
    }

    /// Hands over whatever has been painted since the last time. Write all of it to the pages before drawing.
    pub fn arrived(&mut self) -> Vec<Fresh> {
        let fresh: Vec<Fresh> = self.receiver.try_iter().collect();
        self.busy -= fresh.len();
        for f in &fresh {
            if let Some(held) = self.held.get_mut(&f.key) {
                held.ready = true;
            }
        }
        fresh
    }

    fn room(&mut self, sign: &Sign) -> Option<Slot> {
        let (width, height) = size_of(sign);
        loop {
            if let Some(slot) = self.atlas.take(width, height) {
                return Some(slot);
            }
            // Everything on show stays, and so does whatever is being painted.
            let (&key, _) = self.held.iter().filter(|(_, h)| h.ready && h.seen + 1 < self.frame).min_by_key(|(key, h)| (h.seen, **key))?;
            if let Some(old) = self.held.remove(&key) {
                self.atlas.give_back(old.slot);
            }
        }
    }
}

/// The same number for signs that show the same.
pub fn key_of(sign: &Sign) -> u64 {
    // FNV-1a.
    sign.key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// A picture with its margin, and smaller and smaller copies of it.
fn mips_of(picture: &Picture) -> Vec<Vec<u8>> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let (wide, tall) = (w + MARGIN * 2, h + MARGIN * 2);
    let mut first = Vec::with_capacity(wide * tall * 4);
    for y in 0..tall {
        let row = y.saturating_sub(MARGIN).min(h - 1);
        for x in 0..wide {
            let k = (row * w + x.saturating_sub(MARGIN).min(w - 1)) * 4;
            first.extend_from_slice(&picture.texels[k..k + 4]);
        }
    }
    let mut mips = vec![first];
    for m in 1..MIPS {
        let (pw, nw, nh) = (wide >> (m - 1), wide >> m, tall >> m);
        let before = &mips[m - 1];
        let mut next = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| before[((y * 2 + dy) * pw + x * 2 + dx) * 4 + c];
                    let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                    // Light adds up, and the bytes of sRGB do not.
                    next.push(if c == 3 { (four.iter().map(|v| *v as u32).sum::<u32>() / 4) as u8 } else { mean(four) });
                }
            }
        }
        mips.push(next);
    }
    mips
}

fn mean(four: [u8; 4]) -> u8 {
    // The square is close enough to the curve of sRGB.
    let sum: u32 = four.iter().map(|v| (*v as u32).pow(2)).sum();
    (sum as f32 / 4.).sqrt().round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_never_overlap_and_can_be_used_again() {
        let mut atlas = Atlas::new(2);
        let sizes = [(512, 256), (640, 320), (192, 192), (208, 192), (1024, 320), (256, 256)];
        let mut held: Vec<Slot> = vec![];
        for n in 0..4000_usize {
            let (w, h) = sizes[n * 7 % sizes.len()];
            match atlas.take(w, h) {
                Some(slot) => {
                    for other in &held {
                        let apart = slot.page != other.page || slot.x + slot.width + 16 <= other.x || other.x + other.width + 16 <= slot.x || slot.y + slot.height + 16 <= other.y || other.y + other.height + 16 <= slot.y;
                        assert!(apart, "{slot:?} lies on {other:?}");
                    }
                    assert!(slot.x + slot.width + 8 <= PAGE as u32 && slot.y + slot.height + 8 <= PAGE as u32);
                    assert_eq!([slot.x % 16, slot.y % 16], [8, 8]);
                    held.push(slot);
                }
                None => atlas.give_back(held.swap_remove(n * 31 % held.len())),
            }
        }
        for slot in held.drain(..) {
            atlas.give_back(slot);
        }
        assert!(atlas.shelves.iter().all(|s| s.free == [[0, PAGE as u32]]));
    }
}
