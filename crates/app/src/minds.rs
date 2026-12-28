//! Which model answers: the connected service, or one on this computer that leaves memory when it isn't needed.

use crate::raya::{Face, Status};
use anyhow::{Result, anyhow, bail};
use raya_brain::{
    chat::Chat,
    local::{self, Local, Which},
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

/// The model chosen in the settings, whether it's here or not. `None` lets Raya choose.
pub fn chosen(settings: &Settings) -> Option<Which> {
    match settings.brain.local.trim() {
        "" => None,
        "small" => Some(Which::Known(Size::Small)),
        "middle" => Some(Which::Known(Size::Middle)),
        own => Some(Which::Own(own.into())),
    }
}

/// The local model to use: the one that was chosen, or the best that fits right now, among those that are downloaded.
pub fn suited(home: &Path, settings: &Settings) -> Result<Which> {
    const LITTLE: &str =
        "There is too little memory or battery for a model on this computer right now. Close something, or connect a service.";
    let means = raya_hands::means();
    if let Some(which) = chosen(settings).filter(|which| local::is_ready(home, which)) {
        // One that doesn't fit brings the whole computer to a halt.
        if matches!(which, Which::Own(_)) && local::needs(home, &which) > means.free {
            bail!(LITTLE);
        }
        return Ok(which);
    }
    let ready: Vec<Size> = [Size::Small, Size::Middle].into_iter().filter(|s| local::is_ready(home, &Which::Known(*s))).collect();
    if ready.is_empty() {
        bail!(NONE);
    }
    budget::local(means, settings.saves_power, &ready).map(Which::Known).ok_or_else(|| anyhow!(LITTLE))
}

impl Minds {
    pub fn new(home: &Path) -> Self {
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
            let which = suited(&self.home, settings)?;
            face.status(Status::Waking);
            self.local = Some(Local::start(&self.home, &which)?);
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
