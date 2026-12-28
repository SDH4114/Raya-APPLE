//! The loudspeaker. Raya plays her voice herself, so that she can fall silent at once, speak lower while somebody talks, and tell the
//! microphone what it's about to hear.

use crate::{RATE, echo::Echo, resample::resample};
use anyhow::{Result, anyhow};
use cpal::{
    Data, ErrorKind, SampleFormat, Stream,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// While somebody talks over her.
const LOW: f32 = 0.2;
/// Seconds from loud to silent: at once, but without a click.
const FADE: f32 = 0.04;

/// What goes to the loudspeaker, on its way to the microphone's thread, as speech models hear it.
#[derive(Clone, Default)]
pub struct Played(Arc<Mutex<Vec<f32>>>);

impl Played {
    fn add(&self, samples: &[f32]) {
        let mut all = lock(&self.0);
        // Nobody listens.
        if all.len() > RATE {
            all.clear();
        }
        all.extend_from_slice(samples);
    }
    pub(crate) fn give(&self, echo: &mut Echo) {
        let mut all = lock(&self.0);
        echo.play(&all);
        all.clear();
    }
}

/// Sound that waits to be played, in mono.
struct Queue {
    rate: usize,
    waiting: VecDeque<f32>,
    /// What is on its way out already: the microphone's side has to know it a little earlier.
    ahead: VecDeque<f32>,
    volume: f32,
    wanted: f32,
}

impl Queue {
    fn new(rate: usize) -> Self {
        Self { rate, waiting: VecDeque::new(), ahead: silence(rate), volume: 1.0, wanted: 1.0 }
    }

    /// Another loudspeaker may want another rate.
    fn change(&mut self, rate: usize) {
        if rate != self.rate {
            self.waiting = resample(self.waiting.make_contiguous(), self.rate, rate).into();
            (self.rate, self.ahead) = (rate, silence(rate));
        }
    }

    /// The next sample for the loudspeaker, and the one that will follow it by and by, for the microphone.
    fn next(&mut self) -> (f32, f32) {
        let step = 1.0 / (FADE * self.rate as f32);
        self.volume += (self.wanted - self.volume).clamp(-step, step);
        if self.volume == 0.0 {
            self.waiting.clear();
        }
        let coming = self.waiting.pop_front().unwrap_or_default() * self.volume;
        self.ahead.push_back(coming);
        (self.ahead.pop_front().unwrap_or_default(), coming)
    }
}

fn silence(rate: usize) -> VecDeque<f32> {
    vec![0.0; Echo::AHEAD * rate / RATE].into()
}

/// Sound on its way to the loudspeaker. Any thread may add to it, or say how loud it's to be.
#[derive(Clone)]
pub struct Sound(Arc<Mutex<Queue>>);

impl Default for Sound {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Queue::new(RATE))))
    }
}

impl Sound {
    /// Whole sentences: between two of them there is a pause anyway.
    pub fn add(&self, samples: &[f32], rate: usize) {
        let to = lock(&self.0).rate;
        let samples = resample(samples, rate, to);
        lock(&self.0).waiting.extend(samples);
    }
    /// Seconds still to come.
    pub fn left(&self) -> f64 {
        let queue = lock(&self.0);
        queue.waiting.len() as f64 / queue.rate as f64
    }
    pub fn lower(&self, is_low: bool) {
        let mut queue = lock(&self.0);
        if queue.wanted > 0.0 {
            queue.wanted = if is_low { LOW } else { 1.0 };
        }
    }
    /// Falls silent, and lets go of what was still to come.
    pub fn off(&self) {
        lock(&self.0).wanted = 0.0;
    }
    pub fn on(&self) {
        let mut queue = lock(&self.0);
        queue.waiting.clear();
        (queue.volume, queue.wanted) = (1.0, 1.0);
    }
}

/// The loudspeaker, open for as long as this value lives. It stays on the thread that opened it, as some systems want.
pub struct Loudspeaker {
    _stream: Stream,
    is_broken: Arc<AtomicBool>,
}

impl Loudspeaker {
    pub fn open(sound: &Sound, played: &Played) -> Result<Self> {
        let (stream, is_broken) = open(&sound.0, played)?;
        Ok(Self { _stream: stream, is_broken })
    }
    /// Gone, such as headphones that were taken off.
    pub fn is_broken(&self) -> bool {
        self.is_broken.load(Relaxed)
    }
}

fn open(queue: &Arc<Mutex<Queue>>, played: &Played) -> Result<(Stream, Arc<AtomicBool>)> {
    let device = cpal::default_host().default_output_device().ok_or_else(|| anyhow!("There is no loudspeaker."))?;
    let config = device.default_output_config()?;
    let (rate, channels) = (config.sample_rate() as usize, usize::from(config.channels()).max(1));
    lock(queue).change(rate);
    let is_broken = Arc::new(AtomicBool::new(false));
    let (queue, played, broken) = (queue.clone(), played.clone(), is_broken.clone());
    let mut resampler = crate::resample::Resampler::new(rate, RATE, 1);
    let (mut coming, mut told) = (vec![], vec![]);
    let on_need = move |data: &mut Data, _: &_| {
        let mut queue = lock(&queue);
        let mut next = || {
            let (now, later) = queue.next();
            coming.push(later);
            now
        };
        match data.sample_format() {
            SampleFormat::F32 => fill(data.as_slice_mut::<f32>(), channels, next),
            SampleFormat::I16 => fill(data.as_slice_mut::<i16>(), channels, || (next().clamp(-1.0, 1.0) * 32_767.0) as i16),
            SampleFormat::I32 => fill(data.as_slice_mut::<i32>(), channels, || (next().clamp(-1.0, 1.0) * 2_147_483_000.0) as i32),
            _ => (),
        }
        drop(queue);
        told.clear();
        resampler.process(&coming, &mut told);
        coming.clear();
        played.add(&told);
    };
    let on_error = move |error: cpal::Error| {
        if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
            broken.store(true, Relaxed);
        }
    };
    let stream = device.build_output_stream_raw(config.config(), config.sample_format(), on_need, on_error, None)?;
    stream.play()?;
    Ok((stream, is_broken))
}

/// The same on every channel.
fn fill<T: Copy>(data: Option<&mut [T]>, channels: usize, mut next: impl FnMut() -> T) {
    for frame in data.unwrap_or_default().chunks_mut(channels) {
        frame.fill(next());
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_microphone_knows_first() {
        let mut queue = Queue::new(RATE);
        queue.waiting.extend((1..=5_000).map(|n| n as f32));
        let (now, coming): (Vec<f32>, Vec<f32>) = (0..5_000).map(|_| queue.next()).unzip();
        assert_eq!(coming[0], 1.0);
        assert_eq!(now[..Echo::AHEAD], vec![0.0; Echo::AHEAD]);
        assert_eq!(now[Echo::AHEAD..], coming[..5_000 - Echo::AHEAD]);
    }

    #[test]
    fn silent_at_once_without_a_click() {
        let mut queue = Queue::new(48_000);
        queue.waiting.extend([1.0; 48_000]);
        (0..10_000).for_each(|_| _ = queue.next());
        let sound = Sound(Arc::new(Mutex::new(queue)));
        sound.lower(true);
        sound.off();
        // Too late: she was told to stop.
        sound.lower(false);
        let mut queue = lock(&sound.0);
        let rest: Vec<f32> = (0..9_000).map(|_| queue.next().0).collect();
        assert!(rest.windows(2).all(|p| (p[0] - p[1]).abs() < 0.001));
        let silent = rest.iter().position(|s| *s == 0.0).unwrap();
        assert!(silent < 48_000 / 8, "{silent}");
    }

    #[test]
    fn another_loudspeaker_goes_on_from_there() {
        let mut queue = Queue::new(48_000);
        queue.waiting.extend([0.5; 48_000]);
        queue.change(16_000);
        assert!(queue.waiting.len().abs_diff(16_000) < 3 && queue.ahead.len() == Echo::AHEAD);
    }
}
