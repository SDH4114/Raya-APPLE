//! How Raya hears and speaks: the microphone, a speech model in a process of its own, and the system's voices.

pub mod ears;
mod microphone;
mod mouth;
/// From Outloud, by the same author.
mod resample;
mod sound;

pub use ears::Ears;
pub use microphone::Recorder;
pub use mouth::Mouth;
pub use sound::has_speech;

/// What speech models are given: samples a second, in mono.
pub const RATE: usize = 16_000;
