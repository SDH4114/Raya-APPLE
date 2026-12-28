//! Two short notes: "I'm listening". Quicker than a word, and it doesn't talk over the user.

use cpal::{
    Data, SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{f32::consts::TAU, thread, time::Duration};

const LENGTH: f32 = 0.24;

/// Plays them, and comes back at once. Without a loudspeaker nothing happens.
pub fn chime() {
    thread::spawn(|| {
        let device = cpal::default_host().default_output_device()?;
        let config = device.default_output_config().ok()?;
        let (rate, channels, mut at) = (config.sample_rate() as f32, usize::from(config.channels()).max(1), 0_usize);
        let on_need = move |data: &mut Data, _: &_| {
            let mut next = || {
                at += 1;
                note(((at - 1) / channels) as f32 / rate)
            };
            match data.sample_format() {
                SampleFormat::F32 => data.as_slice_mut::<f32>().into_iter().flatten().for_each(|s| *s = next()),
                SampleFormat::I16 => data.as_slice_mut::<i16>().into_iter().flatten().for_each(|s| *s = (next() * 32_767.0) as i16),
                SampleFormat::I32 => data.as_slice_mut::<i32>().into_iter().flatten().for_each(|s| *s = (next() * 2e9) as i32),
                _ => (),
            }
        };
        let stream = device.build_output_stream_raw(config.config(), config.sample_format(), on_need, |_| (), None).ok()?;
        stream.play().ok()?;
        thread::sleep(Duration::from_secs_f32(LENGTH + 0.15));
        Some(())
    });
}

/// How the sound is `t` seconds in.
fn note(t: f32) -> f32 {
    if t >= LENGTH {
        return 0.0;
    }
    let half = LENGTH / 2.0;
    let (pitch, t) = if t < half { (660.0, t) } else { (880.0, t - half) };
    // Up quickly, down slowly: without a click at either end.
    (t * pitch * TAU).sin() * (t / 0.008).min(1.0) * (1.0 - t / half) * 0.12
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_and_ends_softly() {
        let all: Vec<f32> = (0..16_000).map(|n| note(n as f32 / 16_000.0)).collect();
        assert!(all.windows(2).all(|p| (p[0] - p[1]).abs() < 0.06) && all[0] == 0.0 && all[15_999] == 0.0);
        assert!(all.iter().any(|s| s.abs() > 0.08));
    }
}
