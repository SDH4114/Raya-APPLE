//! How Raya hears and speaks: the microphone, a speech model in a process of its own, and the system's voices.

mod chime;
pub mod ears;
mod echo;
pub mod lively;
mod microphone;
mod mouth;
mod numbers;
mod player;
/// From Outloud, by the same author.
mod resample;
mod sound;
mod standby;
mod system;
mod wave;

pub use chime::chime;
pub use ears::Ears;
pub use echo::Echo;
pub use microphone::Recorder;
pub use mouth::{Mouth, Speaker, whole};
pub use sound::has_speech;
pub use standby::{Phrase, Phrases, Standby};

/// What speech models are given: samples a second, in mono.
pub const RATE: usize = 16_000;
