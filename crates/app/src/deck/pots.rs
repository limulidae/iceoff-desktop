//! What was made into points is kept as long as it is looked at.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::RenderImage;
use iceoff_slides::Step;
use smallvec::SmallVec;

use super::raster::{self, Points, Work};

/// Points, ready for the window, and as a PDF wants them.
pub struct Pot {
    pub key: u64,
    pub drawn: Arc<RenderImage>,
    pub points: Points,
}

/// Something that is still to be made.
pub struct Job {
    pub key: u64,
    size: (u32, u32),
    steps: Option<Vec<Step>>,
    work: Work,
}

impl Job {
    /// It may take a moment, and wants no window.
    pub fn done(self) -> (u64, Option<Pot>) {
        let made = raster::make(self.size, self.steps.as_deref(), &self.work).map(|points| {
            let mut all = image::RgbaImage::from_raw(points.wide, points.high, points.all.clone()).unwrap_or_default();
            // The window wants blue first.
            all.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
            let frames: SmallVec<[image::Frame; 1]> = SmallVec::from_elem(image::Frame::new(all), 1);
            Pot { drawn: Arc::new(RenderImage::new(frames)), key: self.key, points }
        });
        (self.key, made)
    }
}

#[derive(Default)]
pub struct Pots {
    /// What there is, what could not be made, and in which turn it was last wanted.
    all: HashMap<u64, (Option<Arc<Pot>>, u64)>,
    turn: u64,
    pub wanted: Vec<Job>,
    making: Vec<u64>,
    /// All of it is made at once, as for paper.
    pub at_once: bool,
}

/// Fewer points than this are made while the window is painted.
const SMALL: u32 = 60_000;

impl Pots {
    pub fn get(&mut self, key: u64, size: (u32, u32), steps: Option<Vec<Step>>, work: Work) -> Option<Arc<Pot>> {
        if let Some(p) = self.all.get_mut(&key) {
            p.1 = self.turn;
            return p.0.clone();
        }
        let is_picture = matches!(work, Work::Picture { .. });
        let job = Job { key, size, steps, work };
        if self.at_once || !is_picture && size.0.saturating_mul(size.1) < SMALL {
            let made = job.done().1.map(Arc::new);
            self.all.insert(key, (made.clone(), self.turn));
            return made;
        }
        if !self.making.contains(&key) {
            self.making.push(key);
            self.wanted.push(job);
        }
        None
    }

    pub fn put(&mut self, (key, pot): (u64, Option<Pot>)) {
        self.making.retain(|k| *k != key);
        self.all.insert(key, (pot.map(Arc::new), self.turn));
    }

    /// A new picture of the window begins. Gives back what nobody has looked at for long.
    pub fn next(&mut self) -> Vec<Arc<RenderImage>> {
        self.turn += 1;
        if self.turn % 64 != 0 {
            return vec![];
        }
        let old = self.turn.saturating_sub(240);
        let gone: Vec<u64> = self.all.iter().filter(|(_, p)| p.1 < old).map(|(k, _)| *k).collect();
        gone.iter().filter_map(|k| self.all.remove(k)?.0).map(|p| p.drawn.clone()).collect()
    }
}
