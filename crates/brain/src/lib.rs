//! Raya's thinking: models on this computer or behind an API, and how they use tools and drive apps.

pub mod assistant;
pub mod chat;
pub mod download;
pub mod drive;
mod kept;
pub mod lively;
pub mod local;
mod mlx;
pub mod own;
pub mod services;
pub mod web;

pub use chat::{Answer, Call, Endpoint, Mind};
