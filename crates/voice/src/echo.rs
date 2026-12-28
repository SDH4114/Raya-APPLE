//! Takes Raya's own voice out of what the microphone hears, so that she can be interrupted while she talks.
//!
//! What she plays is known. How the room changes it on the way to the microphone is learned from the sound itself: a Kalman filter for
//! each pitch, in blocks (Enzner and Vary 2006, with partitions as by Kuech, Mabande and Enzner 2014). It slows down by itself while
//! somebody speaks over her, so nothing has to decide when that is.

use crate::RATE;
use std::{collections::VecDeque, f32::consts::PI};

/// 16 ms.
const BLOCK: usize = 256;
const SIZE: usize = BLOCK * 2;
const PITCHES: usize = BLOCK + 1;
/// Half a second: the way through the sound card, a wireless loudspeaker, and the room.
const PARTS: usize = 32;
/// The room changes a little all the time.
const STAYS: f32 = 0.9995;
/// How much of what may still be left of the echo is turned down. More takes more of the other voice with it (docs/benchmarks.md).
const UNSURE: f32 = 0.2;
/// What a small loudspeaker adds of its own can't be learned.
const DISTORTION: f32 = 0.02;
const LEAST: f32 = 0.2;

#[derive(Clone, Copy, Default)]
struct Wave {
    re: f32,
    im: f32,
}

impl Wave {
    fn times(self, other: Self) -> Self {
        Self { re: self.re * other.re - self.im * other.im, im: self.re * other.im + self.im * other.re }
    }
    fn plus(self, other: Self) -> Self {
        Self { re: self.re + other.re, im: self.im + other.im }
    }
    fn by(self, much: f32) -> Self {
        Self { re: self.re * much, im: self.im * much }
    }
    fn mirrored(self) -> Self {
        Self { re: self.re, im: -self.im }
    }
    fn power(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
}

type Spectrum = [Wave; PITCHES];

pub struct Echo {
    turns: [Wave; SIZE / 2],
    /// What she has played and the microphone hasn't been given yet.
    played: VecDeque<f32>,
    /// Reading of `played` has begun; it waits for a little of it first, because both come in uneven pieces.
    is_reading: bool,
    heard: Vec<f32>,
    before: [f32; BLOCK],
    /// The newest part of what was played is at `at`.
    sound: Vec<Spectrum>,
    at: usize,
    way: Vec<Spectrum>,
    /// How far off `way` may still be.
    doubt: Vec<[f32; PITCHES]>,
    others: [f32; PITCHES],
    /// The second half of the last cleaned block, to blend into the next.
    blend: [f32; BLOCK],
    last: [f32; BLOCK],
    gain: [f32; PITCHES],
    /// Blocks since something was played: afterwards the room still rings.
    quiet: usize,
}

impl Default for Echo {
    fn default() -> Self {
        let turn = |n: usize| {
            let (im, re) = (-2.0 * PI * n as f32 / SIZE as f32).sin_cos();
            Wave { re, im }
        };
        Self {
            turns: std::array::from_fn(turn),
            played: VecDeque::new(),
            is_reading: false,
            heard: vec![],
            before: [0.0; BLOCK],
            sound: vec![[Wave::default(); PITCHES]; PARTS],
            at: 0,
            way: vec![[Wave::default(); PITCHES]; PARTS],
            doubt: vec![[1.0; PITCHES]; PARTS],
            others: [0.0; PITCHES],
            blend: [0.0; BLOCK],
            last: [0.0; BLOCK],
            gain: [1.0; PITCHES],
            quiet: PARTS * 2,
        }
    }
}

impl Echo {
    /// How long before it's heard a sound has to be given to `play`, in samples: it must never come after its own echo.
    pub const AHEAD: usize = RATE / 16;

    /// What the loudspeaker is about to play.
    pub fn play(&mut self, samples: &[f32]) {
        self.played.extend(samples);
        // The microphone is off, or far behind.
        let most = RATE;
        if self.played.len() > most {
            self.played.drain(..self.played.len() - most);
        }
    }

    /// Adds what the microphone heard, without her voice, to `out`. It comes in blocks, one block late.
    pub fn clean(&mut self, heard: &[f32], out: &mut Vec<f32>) {
        self.heard.extend_from_slice(heard);
        let all = std::mem::take(&mut self.heard);
        let (blocks, rest) = all.as_chunks::<BLOCK>();
        for block in blocks {
            self.block(block, out);
        }
        self.heard.extend_from_slice(rest);
    }

    fn block(&mut self, heard: &[f32; BLOCK], out: &mut Vec<f32>) {
        if self.played.is_empty() {
            self.is_reading = false;
        } else if self.played.len() >= BLOCK * 2 {
            self.is_reading = true;
        }
        let mut played = [0.0; BLOCK];
        if self.is_reading {
            for (to, from) in played.iter_mut().zip(self.played.drain(..BLOCK.min(self.played.len()))) {
                *to = from;
            }
        }
        self.quiet = if played.iter().any(|s| s.abs() > 1e-5) { 0 } else { self.quiet + 1 };
        // Long after the last word there is nothing to take out, and nothing to compute.
        if self.quiet >= PARTS * 2 {
            out.extend((0..BLOCK).map(|n| self.blend[n] + self.last[n] * rise(n)));
            self.blend = std::array::from_fn(|n| heard[n] * (1.0 - rise(n)));
            self.last = *heard;
            return;
        }
        let left = self.without_echo(heard, &played);
        self.turn_down(&left, out);
    }

    fn without_echo(&mut self, heard: &[f32; BLOCK], played: &[f32; BLOCK]) -> [f32; BLOCK] {
        let mut now = [Wave::default(); SIZE];
        for n in 0..BLOCK {
            now[n].re = self.before[n];
            now[n + BLOCK].re = played[n];
        }
        self.before = *played;
        self.turn(&mut now);
        self.at = (self.at + PARTS - 1) % PARTS;
        self.sound[self.at].copy_from_slice(&now[..PITCHES]);

        let mut echo = [Wave::default(); PITCHES];
        let mut unsure = [0.0; PITCHES];
        for part in 0..PARTS {
            let sound = &self.sound[(self.at + part) % PARTS];
            for k in 0..PITCHES {
                self.doubt[part][k] = STAYS * STAYS * self.doubt[part][k] + (1.0 - STAYS * STAYS) * self.way[part][k].power();
                echo[k] = echo[k].plus(self.way[part][k].times(sound[k]));
                unsure[k] += sound[k].power() * self.doubt[part][k];
            }
        }
        let echo = self.back(&echo);
        let left: [f32; BLOCK] = std::array::from_fn(|n| heard[n] - echo[n + BLOCK]);

        let mut wrong = [Wave::default(); SIZE];
        for n in 0..BLOCK {
            wrong[n + BLOCK].re = left[n];
        }
        self.turn(&mut wrong);
        for k in 0..PITCHES {
            self.others[k] = 0.8 * self.others[k] + 0.2 * wrong[k].power();
        }
        for part in 0..PARTS {
            let sound = self.sound[(self.at + part) % PARTS];
            let mut change = [Wave::default(); PITCHES];
            for k in 0..PITCHES {
                let step = self.doubt[part][k] / (unsure[k] + 2.0 * self.others[k] + 1e-6);
                change[k] = sound[k].mirrored().times(wrong[k]).by(step);
                self.doubt[part][k] *= (1.0 - 0.5 * step * sound[k].power()).max(0.0);
            }
            // A part is as long as a block; whatever goes beyond is an error of computing in circles.
            let mut change = self.back(&change).map(|re| Wave { re, im: 0.0 });
            change[BLOCK..].fill(Wave::default());
            self.turn(&mut change);
            for k in 0..PITCHES {
                self.way[part][k] = self.way[part][k].plus(change[k]);
            }
        }
        left
    }

    /// Turns down the pitches where some of the echo is still left.
    fn turn_down(&mut self, left: &[f32; BLOCK], out: &mut Vec<f32>) {
        let mut now = [Wave::default(); SIZE];
        for n in 0..BLOCK {
            now[n].re = self.last[n] * rise(n);
            now[n + BLOCK].re = left[n] * (1.0 - rise(n));
        }
        self.last = *left;
        self.turn(&mut now);
        for k in 0..PITCHES {
            let (mut echo, mut unsure) = (Wave::default(), 0.0);
            for part in 0..PARTS {
                let sound = self.sound[(self.at + part) % PARTS][k];
                echo = echo.plus(self.way[part][k].times(sound));
                unsure += sound.power() * self.doubt[part][k];
            }
            let still = UNSURE * unsure + DISTORTION * echo.power();
            let gain = (1.0 - still / (now[k].power() + 1e-9)).max(LEAST);
            // Up at once, for the beginnings of words; down slowly, or it warbles.
            self.gain[k] = if gain > self.gain[k] { gain } else { 0.6 * self.gain[k] + 0.4 * gain };
        }
        let quieter: Spectrum = std::array::from_fn(|k| now[k].by(self.gain[k]));
        let sound = self.back(&quieter);
        out.extend((0..BLOCK).map(|n| self.blend[n] + sound[n]));
        self.blend.copy_from_slice(&sound[BLOCK..]);
    }

    /// Back from pitches to sound.
    fn back(&self, spectrum: &Spectrum) -> [f32; SIZE] {
        // The same way forth, of the mirror image.
        let mut all = [Wave::default(); SIZE];
        for (k, wave) in spectrum.iter().enumerate() {
            all[k] = wave.mirrored();
            if k > 0 && k < BLOCK {
                all[SIZE - k] = *wave;
            }
        }
        self.turn(&mut all);
        all.map(|w| w.re / SIZE as f32)
    }

    /// The Fourier transform.
    fn turn(&self, all: &mut [Wave; SIZE]) {
        let bits = SIZE.trailing_zeros();
        for n in 0..SIZE {
            let other = n.reverse_bits() >> (usize::BITS - bits);
            if other > n {
                all.swap(n, other);
            }
        }
        let mut half = 1;
        while half < SIZE {
            for start in (0..SIZE).step_by(half * 2) {
                for n in 0..half {
                    let turned = all[start + n + half].times(self.turns[n * (SIZE / 2 / half)]);
                    let own = all[start + n];
                    all[start + n] = own.plus(turned);
                    all[start + n + half] = own.plus(turned.by(-1.0));
                }
            }
            half *= 2;
        }
    }
}

/// From 0 to 1 over a block, such that what rises and what falls make a whole.
fn rise(n: usize) -> f32 {
    (PI * (n as f32 + 0.5) / SIZE as f32).sin().powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like speech: noise that comes and goes, the same each time.
    fn babble(seed: u64, seconds: usize) -> Vec<f32> {
        let (mut seed, mut last) = (seed, 0.0);
        let mut noise = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 40) as f32 / (1 << 23) as f32 - 1.0
        };
        let sound = |n: usize| {
            last = 0.7 * last + 0.3 * noise();
            last * (n as f32 / RATE as f32 * 9.0).sin().max(0.0) * 0.5
        };
        (0..seconds * RATE).map(sound).collect()
    }
    /// Later, softer, and once more from a wall.
    fn room(sound: &[f32]) -> Vec<f32> {
        let at = |n: usize, late: usize| if n < late { 0.0 } else { sound[n - late] };
        (0..sound.len()).map(|n| 0.4 * at(n, 1_900) - 0.2 * at(n, 2_600) + 0.1 * at(n, 4_000)).collect()
    }
    /// As the sound card and the microphone bring it: in pieces of their own.
    fn clean(her: &[f32], heard: &[f32]) -> Vec<f32> {
        let (mut echo, mut out, mut told) = (Echo::default(), vec![], 0);
        for (n, piece) in heard.chunks(171).enumerate() {
            let until = her.len().min((n * 171 / 470 + 1) * 470);
            echo.play(&her[told..until.max(told)]);
            told = until.max(told);
            echo.clean(piece, &mut out);
        }
        out
    }
    fn power(sound: &[f32]) -> f32 {
        sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32
    }

    #[test]
    fn her_own_voice_goes_and_another_stays() {
        let her = babble(1, 8);
        let echo = room(&her);
        let left = clean(&her, &echo);
        let late = 4 * RATE..7 * RATE;
        assert!(power(&left[late.clone()]) < 0.01 * power(&echo[late.clone()]), "{}", power(&left[late.clone()]) / power(&echo[late]));
        // Somebody speaks for a second, as loud as she.
        let other = room(&babble(2, 1));
        let mut both = echo;
        both.iter_mut().skip(5 * RATE).zip(&other).for_each(|(b, o)| *b += o);
        let left = clean(&her, &both);
        let part = &left[5 * RATE + BLOCK..][..RATE];
        let alike = part.iter().zip(&other).map(|(a, b)| a * b).sum::<f32>() / RATE as f32 / (power(part) * power(&other)).sqrt();
        assert!(alike > 0.8, "{alike}");
        // And afterwards she's taken out as before.
        assert!(power(&left[7 * RATE..15 * RATE / 2]) < 0.05 * power(&both[7 * RATE..15 * RATE / 2]));
    }

    #[test]
    fn without_her_voice_nothing_changes() {
        let heard = babble(3, 3);
        let left = clean(&[], &heard);
        assert!(left.len() > heard.len() - BLOCK);
        assert!(left[BLOCK..].iter().zip(&heard).all(|(a, b)| (a - b).abs() < 1e-5));
    }
}
