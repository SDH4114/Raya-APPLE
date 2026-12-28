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
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::Duration,
};

const SILENCE: f32 = -75.0;

struct Taken {
    samples: Mutex<Vec<f32>>,
    /// Loudness right now, in decibels below the loudest possible, as bits.
    level: AtomicU32,
    is_broken: AtomicBool,
}

/// Records the system's microphone into memory until dropped. Nothing is ever written to a file.
pub struct Recorder {
    taken: Arc<Taken>,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Recorder {
    pub fn start() -> Result<Self> {
        let taken = Arc::new(Taken { samples: Mutex::default(), level: SILENCE.to_bits().into(), is_broken: false.into() });
        let (stop, stopped) = mpsc::channel::<()>();
        let (ready, started) = mpsc::channel();
        let own = taken.clone();
        // The stream lives on a thread of its own, as some systems want.
        let thread = thread::spawn(move || match listen(own) {
            Ok(stream) => {
                let _ = ready.send(Ok(()));
                let _ = stopped.recv();
                drop(stream);
            }
            Err(error) => drop(ready.send(Err(error))),
        });
        // A question about permission can hold it up; the shortcut must not hang with it.
        started.recv_timeout(Duration::from_secs(10)).map_err(|_| anyhow!("The microphone doesn't answer."))??;
        Ok(Self { taken, stop: Some(stop), thread: Some(thread) })
    }

    /// How loud it is, from 0 to 1, for showing.
    pub fn level(&self) -> f32 {
        ((f32::from_bits(self.taken.level.load(Relaxed)) + 60.0) / 50.0).clamp(0.0, 1.0)
    }
    pub fn seconds(&self) -> f64 {
        self.samples().len() as f64 / RATE as f64
    }
    /// The microphone was unplugged, or something like that.
    pub fn is_broken(&self) -> bool {
        self.taken.is_broken.load(Relaxed)
    }
    /// Whether something was said and then nothing for a while.
    pub fn is_over(&self, quiet: f64) -> bool {
        crate::sound::is_over(&self.samples(), quiet)
    }
    fn samples(&self) -> std::sync::MutexGuard<'_, Vec<f32>> {
        self.taken.samples.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends it and gives what was recorded.
    pub fn finish(mut self) -> Vec<f32> {
        self.stop();
        std::mem::take(&mut *self.samples())
    }
    fn stop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
    }
}

fn listen(taken: Arc<Taken>) -> Result<Stream> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| anyhow!("There is no microphone."))?;
    let config = device.default_input_config()?;
    let channels = usize::from(config.channels()).max(1);
    let mut resampler = Resampler::new(config.sample_rate() as usize, RATE, 1);
    let (mut all, mut mono, mut out) = (vec![], vec![], vec![]);
    let errors = taken.clone();
    let on_error = move |error: cpal::Error| {
        if !matches!(error.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) {
            errors.is_broken.store(true, Relaxed);
        }
    };
    let on_sound = move |data: &Data, _: &_| {
        to_floats(data, &mut all);
        mono.clear();
        mono.extend(all.chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
        out.clear();
        resampler.process(&mono, &mut out);
        if out.is_empty() {
            return;
        }
        let power = out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32;
        taken.level.store((20.0 * power.sqrt().max(1e-6).log10()).max(SILENCE).to_bits(), Relaxed);
        taken.samples.lock().unwrap_or_else(PoisonError::into_inner).extend_from_slice(&out);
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
