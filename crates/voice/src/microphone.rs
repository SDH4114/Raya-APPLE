//! Recording.

use crate::{RATE, resample::Resampler};
use anyhow::{Result, anyhow};
use cpal::{
    Data, ErrorKind, SampleFormat, Stream,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::Duration,
};

const SILENCE: f32 = -75.0;

/// The system's microphone, on for as long as this value lives. Nothing is ever written to a file.
pub(crate) struct Microphone {
    is_broken: Arc<AtomicBool>,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Microphone {
    /// `on_samples` gets the sound as speech models want it, on a thread that must not wait for anything.
    pub fn open(on_samples: impl FnMut(&[f32]) + Send + 'static) -> Result<Self> {
        let is_broken = Arc::new(AtomicBool::default());
        let (stop, stopped) = mpsc::channel::<()>();
        let (ready, started) = mpsc::channel();
        let own = is_broken.clone();
        // The stream lives on a thread of its own, as some systems want.
        let thread = thread::spawn(move || match listen(on_samples, own) {
            Ok(stream) => {
                let _ = ready.send(Ok(()));
                let _ = stopped.recv();
                drop(stream);
            }
            Err(error) => drop(ready.send(Err(error))),
        });
        // A question about permission can hold it up; the shortcut must not hang with it.
        started.recv_timeout(Duration::from_secs(10)).map_err(|_| anyhow!("The microphone doesn't answer."))??;
        Ok(Self { is_broken, stop: Some(stop), thread: Some(thread) })
    }

    /// It was unplugged, or something like that.
    pub fn is_broken(&self) -> bool {
        self.is_broken.load(Relaxed)
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Default)]
struct Taken {
    samples: Vec<f32>,
    /// Loudness right now, in decibels below the loudest possible.
    level: f32,
}

/// Records into memory until it's finished or dropped.
pub struct Recorder {
    taken: Arc<Mutex<Taken>>,
    microphone: Microphone,
}

impl Recorder {
    pub fn start() -> Result<Self> {
        let taken = Arc::new(Mutex::new(Taken { level: SILENCE, ..Default::default() }));
        let own = taken.clone();
        let microphone = Microphone::open(move |samples| {
            let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
            let mut taken = own.lock().unwrap_or_else(PoisonError::into_inner);
            taken.level = 20.0 * power.sqrt().max(1e-6).log10();
            taken.samples.extend_from_slice(samples);
        })?;
        Ok(Self { taken, microphone })
    }

    /// How loud it is, from 0 to 1, for showing.
    pub fn level(&self) -> f32 {
        shown(self.taken().level)
    }
    pub fn seconds(&self) -> f64 {
        self.taken().samples.len() as f64 / RATE as f64
    }
    pub fn is_broken(&self) -> bool {
        self.microphone.is_broken()
    }
    /// Whether something was said and then nothing for a while.
    pub fn is_over(&self, quiet: f64) -> bool {
        crate::sound::is_over(&self.taken().samples, quiet)
    }
    fn taken(&self) -> std::sync::MutexGuard<'_, Taken> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends it and gives what was recorded.
    pub fn finish(self) -> Vec<f32> {
        drop(self.microphone);
        std::mem::take(&mut self.taken.lock().unwrap_or_else(PoisonError::into_inner).samples)
    }
}

/// Decibels as something between 0 and 1.
pub(crate) fn shown(level: f32) -> f32 {
    ((level + 60.0) / 50.0).clamp(0.0, 1.0)
}

fn listen(mut on_samples: impl FnMut(&[f32]) + Send + 'static, is_broken: Arc<AtomicBool>) -> Result<Stream> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| anyhow!("There is no microphone."))?;
    let config = device.default_input_config()?;
    let channels = usize::from(config.channels()).max(1);
    let mut resampler = Resampler::new(config.sample_rate() as usize, RATE, 1);
    let (mut all, mut mono, mut out) = (vec![], vec![], vec![]);
    let on_error = move |error: cpal::Error| {
        if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) {
            is_broken.store(true, Relaxed);
        }
    };
    let on_sound = move |data: &Data, _: &_| {
        to_floats(data, &mut all);
        mono.clear();
        mono.extend(all.chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
        out.clear();
        resampler.process(&mono, &mut out);
        if !out.is_empty() {
            on_samples(&out);
        }
    };
    let stream = device.build_input_stream_raw(config.config(), config.sample_format(), on_sound, on_error, None)?;
    stream.play()?;
    Ok(stream)
}

fn to_floats(data: &Data, out: &mut Vec<f32>) {
    out.clear();
    match data.sample_format() {
        SampleFormat::F32 => out.extend(data.as_slice::<f32>().unwrap_or_default()),
        SampleFormat::I16 => out.extend(data.as_slice::<i16>().unwrap_or_default().iter().map(|s| f32::from(*s) / 32_768.0)),
        SampleFormat::I32 => out.extend(data.as_slice::<i32>().unwrap_or_default().iter().map(|s| *s as f32 / 2_147_483_648.0)),
        SampleFormat::U16 => out.extend(data.as_slice::<u16>().unwrap_or_default().iter().map(|s| (f32::from(*s) - 32_768.0) / 32_768.0)),
        SampleFormat::U8 => out.extend(data.as_slice::<u8>().unwrap_or_default().iter().map(|s| (f32::from(*s) - 128.0) / 128.0)),
        _ => (),
    }
}
