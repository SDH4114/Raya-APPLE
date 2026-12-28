//! Changes how many samples a second a sound has, piece by piece as it comes in.

use std::f64::consts::PI;

/// Zero crossings of the filter on each side: more is steeper.
const REACH: f64 = 24.0;

pub struct Resampler {
    channels: usize,
    /// The ratio of the rates in lowest terms: `up` new samples for every `down` old ones.
    up: usize,
    down: usize,
    /// One filter for each place a new sample can fall between two old ones.
    filters: Vec<f32>,
    length: usize,
    /// Interleaved, starting `length / 2 - 1` frames before the first new sample still to come.
    waiting: Vec<f32>,
    phase: usize,
}

impl Resampler {
    pub fn new(from: usize, to: usize, channels: usize) -> Self {
        let divisor = gcd(from, to);
        let (up, down) = (to / divisor, from / divisor);
        // Going down, what the new rate can't hold has to go, or it comes back as noise.
        let cutoff = if up == down { 1.0 } else { (up as f64 / down as f64).min(1.0) * 0.95 };
        let half = (REACH / cutoff).ceil() as usize;
        let length = half * 2;
        let mut filters = Vec::with_capacity(up * length);
        if up != down {
            for phase in 0..up {
                let row: Vec<f64> = (0..length)
                    .map(|i| {
                        let x = i as f64 - (half - 1) as f64 - phase as f64 / up as f64;
                        let window = (PI * x / (2.0 * half as f64)).cos().powi(2);
                        let sinc = if x == 0.0 { 1.0 } else { (PI * x * cutoff).sin() / (PI * x * cutoff) };
                        sinc * window
                    })
                    .collect();
                let sum: f64 = row.iter().sum();
                filters.extend(row.iter().map(|v| (v / sum) as f32));
            }
        }
        Self { channels, up, down, filters, length, waiting: vec![0.0; (half - 1) * channels], phase: 0 }
    }

    /// Adds the interleaved samples of `input`, resampled, to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.up == self.down {
            out.extend_from_slice(input);
            return;
        }
        self.waiting.extend_from_slice(input);
        let frames = self.waiting.len() / self.channels;
        let mut at = 0;
        while at + self.length <= frames {
            let filter = &self.filters[self.phase * self.length..][..self.length];
            let piece = &self.waiting[at * self.channels..][..self.length * self.channels];
            match self.channels {
                1 => out.push(dot(piece, filter)),
                2 => {
                    let (mut left, mut right) = (0.0, 0.0);
                    for (pair, f) in piece.as_chunks::<2>().0.iter().zip(filter) {
                        left += pair[0] * f;
                        right += pair[1] * f;
                    }
                    out.extend([left, right]);
                }
                channels => {
                    out.extend((0..channels).map(|c| piece[c..].iter().step_by(channels).zip(filter).map(|(s, f)| s * f).sum::<f32>()));
                }
            }
            self.phase += self.down;
            at += self.phase / self.up;
            self.phase %= self.up;
        }
        self.waiting.drain(..at.min(frames) * self.channels);
    }

    /// What is still held back at the end.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if self.up != self.down {
            self.process(&vec![0.0; self.length / 2 * self.channels], out);
        }
    }
}

/// A whole sound.
pub fn resample(samples: &[f32], from: usize, to: usize) -> Vec<f32> {
    let mut resampler = Resampler::new(from, to, 1);
    let mut out = Vec::with_capacity(samples.len() * to / from + 64);
    resampler.process(samples, &mut out);
    resampler.finish(&mut out);
    out
}

/// Eight sums side by side, which the processor does at once.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 8];
    let ((a, rest_a), (b, rest_b)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = rest_a.iter().zip(rest_b).map(|(x, y)| x * y).sum();
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    sums.iter().sum::<f32>() + rest
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: usize, hz: f64, seconds: f64) -> Vec<f32> {
        (0..(rate as f64 * seconds) as usize).map(|i| (2.0 * PI * hz * i as f64 / rate as f64).sin() as f32).collect()
    }

    #[test]
    fn a_tone_stays_the_same_tone_in_time() {
        for (from, to) in [(48_000, 16_000), (44_100, 16_000), (44_100, 48_000), (8_000, 16_000), (16_000, 16_000)] {
            let out = resample(&tone(from, 440.0, 1.0), from, to);
            let expected = tone(to, 440.0, 1.0);
            assert!(out.len().abs_diff(expected.len()) <= 2, "{from} to {to}: {}", out.len());
            let worst = out.iter().zip(&expected).skip(200).take(to - 600).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(worst < 0.002, "{from} to {to}: {worst}");
        }
    }

    #[test]
    fn what_doesnt_fit_is_gone() {
        let out = resample(&tone(48_000, 10_000.0, 0.5), 48_000, 16_000);
        assert!(out.iter().skip(200).take(7_000).all(|s| s.abs() < 0.002));
    }

    #[test]
    fn pieces_give_the_same_as_the_whole_in_stereo() {
        let sound = tone(44_100, 300.0, 0.3);
        let run = |size: usize| {
            let (mut resampler, mut out) = (Resampler::new(44_100, 48_000, 2), vec![]);
            sound.chunks(size * 2).for_each(|piece| resampler.process(piece, &mut out));
            resampler.finish(&mut out);
            out
        };
        assert_eq!(run(77), run(100_000));
    }
}
