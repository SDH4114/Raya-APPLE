//! Where in a recording somebody speaks.

use crate::RATE;
use std::ops::Range;

/// 20 ms.
const FRAME: usize = RATE / 50;
/// Whisper reads 30 seconds at a time.
const LONGEST: usize = 28 * 50;

fn levels(samples: &[f32]) -> Vec<f32> {
    samples.chunks(FRAME).map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt()).collect()
}

/// How loud a frame has to be to count as speech, or `None` when there is none anywhere.
fn threshold(levels: &[f32]) -> Option<f32> {
    let mut sorted = levels.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = |share: f64| sorted.get((sorted.len() as f64 * share) as usize).copied().unwrap_or_default();
    let (noise, loud) = (at(0.1), at(0.95));
    // Speech rises and falls; a fan or an empty room stays level.
    if loud < 0.002 || loud < noise * 3.0 && loud < 0.03 {
        return None;
    }
    let floor = (noise * 2.5).max(loud * 0.08).min(loud * 0.6);
    // A click or a key press is shorter than any word.
    (levels.iter().filter(|l| **l > floor).count() >= 6).then_some(floor)
}

/// Whether anything was said. A model given silence makes something up.
pub fn has_speech(samples: &[f32]) -> bool {
    threshold(&levels(samples)).is_some()
}

/// Whether something was said and then nothing for `quiet` seconds.
pub(crate) fn is_over(samples: &[f32], quiet: f64) -> bool {
    let levels = levels(samples);
    let Some(floor) = threshold(&levels) else { return false };
    levels.iter().rev().take_while(|l| **l <= floor).count() as f64 / 50.0 >= quiet
}

/// Pieces short enough for the model, cut where it's quietest.
pub(crate) fn pieces(samples: &[f32]) -> Vec<Range<usize>> {
    let levels = levels(samples);
    let (mut found, mut start) = (vec![], 0);
    while start < levels.len() {
        let mut end = levels.len();
        if end - start > LONGEST {
            // Never in the first half: that would make many small ones.
            let middle = start + LONGEST / 2;
            end = middle + (0..LONGEST / 2).min_by(|a, b| levels[middle + a].total_cmp(&levels[middle + b])).unwrap_or(LONGEST / 2) + 1;
        }
        found.push(start * FRAME..samples.len().min(end * FRAME));
        start = end;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone as loud as asked for each part, in seconds.
    fn sound(parts: &[(f64, f32)]) -> Vec<f32> {
        parts.iter().flat_map(|(seconds, loud)| (0..(seconds * RATE as f64) as usize).map(move |i| (i as f32 * 0.1).sin() * loud)).collect()
    }

    #[test]
    fn speech_or_not() {
        assert!(has_speech(&sound(&[(0.5, 0.002), (1.0, 0.2), (0.5, 0.002)])));
        assert!(!has_speech(&[]) && !has_speech(&sound(&[(2.0, 0.0)])));
        // A fan, and a click.
        assert!(!has_speech(&sound(&[(2.0, 0.01)])) && !has_speech(&sound(&[(1.0, 0.001), (0.04, 0.5), (1.0, 0.001)])));
    }

    #[test]
    fn over_after_a_pause() {
        assert!(!is_over(&sound(&[(3.0, 0.001)]), 1.0));
        assert!(!is_over(&sound(&[(0.5, 0.001), (1.0, 0.2), (0.5, 0.001)]), 1.0));
        assert!(is_over(&sound(&[(0.5, 0.001), (1.0, 0.2), (1.2, 0.001)]), 1.0));
    }

    #[test]
    fn long_ones_are_cut_in_a_pause() {
        let long = sound(&[(20.0, 0.2), (0.5, 0.0), (30.0, 0.2)]);
        let cut = pieces(&long);
        assert!((20 * RATE..=RATE * 41 / 2).contains(&cut[0].end), "{cut:?}");
        assert_eq!((cut[0].start, cut.last().unwrap().end), (0, long.len()));
        assert!(cut.windows(2).all(|p| p[0].end == p[1].start) && cut.iter().all(|p| p.len() <= 28 * RATE));
        assert_eq!(pieces(&long[..RATE]).len(), 1);
    }
}
