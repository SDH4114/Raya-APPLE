//! Which model answers: the connected service, or one on this computer that leaves memory when it isn't needed.

use crate::raya::{Face, Status};
use anyhow::{Result, bail};
use raya_brain::{
    chat::Chat,
    local::{self, Local},
    services,
};
use raya_core::{
    budget::{self, Size},
    settings::{Keys, Prefers, Settings},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Minds {
    home: PathBuf,
    local: Option<Local>,
}

pub const NONE: &str = "Raya has no model yet. Open her settings and choose one: on this computer, or a service.";

/// The local model to use: the one that was chosen, or the best that fits right now, among those that are downloaded.
pub fn suited(home: &Path, settings: &Settings) -> Result<Size> {
    let is_ready = |size: &Size| local::is_ready(home, *size);
    let chosen = match settings.brain.local.as_str() {
        "small" => Some(Size::Small),
        "middle" => Some(Size::Middle),
        _ => None,
    };
    if let Some(size) = chosen.filter(is_ready) {
        return Ok(size);
    }
    let ready: Vec<Size> = [Size::Small, Size::Middle].into_iter().filter(is_ready).collect();
    if ready.is_empty() {
        bail!(NONE);
    }
    match budget::local(raya_hands::means(), settings.saves_power) {
        Some(Size::Middle) if ready.contains(&Size::Middle) => Ok(Size::Middle),
        Some(_) if ready.contains(&Size::Small) => Ok(Size::Small),
        _ => bail!("There is too little memory or battery for a model on this computer right now. Close something, or connect a service."),
    }
}

impl Minds {
    pub fn new(home: &Path) -> Self {
        raya_hands::end_orphans(&home.join("engine"));
        Self { home: home.into(), local: None }
    }

    pub fn get(&mut self, settings: &Settings, face: &mut dyn Face) -> Result<Chat> {
        if settings.brain.prefers == Prefers::Auto
            && let Some(endpoint) = services::connected(&settings.brain, &Keys::load(&self.home)?)?
        {
            return Ok(Chat::new(endpoint));
        }
        self.own(settings, face)
    }

    /// The model on this computer.
    pub fn own(&mut self, settings: &Settings, face: &mut dyn Face) -> Result<Chat> {
        // One that runs already stays, though another might suit better by now: loading costs more than it saves.
        if self.local.as_mut().is_none_or(|l| !l.is_alive()) {
            self.local = None;
            let size = suited(&self.home, settings)?;
            face.status(Status::Waking);
            self.local = Some(Local::start(&self.home, size)?);
        }
        self.touch();
        let Some(local) = &self.local else { bail!(NONE) };
        Ok(Chat::new(local.endpoint.clone()))
    }

    pub fn touch(&mut self) {
        if let Some(local) = &mut self.local {
            local.touch();
        }
    }

    /// Lets the model go once it has had nothing to do for so long. To be called now and then.
    pub fn rest(&mut self, after: Duration) {
        self.local.take_if(|l| l.is_idle(after));
    }
}
