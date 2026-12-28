//! Which model this computer can afford right now.

/// What the computer has to spare.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Means {
    /// In gigabytes: all there is, and what programs could still get.
    pub memory: f64,
    pub free: f64,
    pub is_on_battery: bool,
    /// In percent; 100 without a battery.
    pub battery: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// Qwen3.5 2B.
    Small,
    /// Qwen3.5 4B.
    Middle,
}

impl Size {
    /// Gigabytes it takes while it runs, with room for the conversation.
    pub fn needs(self) -> f64 {
        match self {
            Size::Small => 2.0,
            Size::Middle => 3.8,
        }
    }
}

/// The largest local model that leaves the computer usable, or `None` when even the small one would hurt.
pub fn local(means: Means, saves_power: bool) -> Option<Size> {
    let is_saving = saves_power && means.is_on_battery;
    if is_saving && means.battery <= 15 {
        return None;
    }
    let fits = |size: Size| size.needs() <= means.memory / 4.0 && size.needs() <= means.free * 0.7;
    if fits(Size::Middle) && !is_saving {
        Some(Size::Middle)
    } else {
        fits(Size::Small).then_some(Size::Small)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn means(memory: f64, free: f64) -> Means {
        Means { memory, free, is_on_battery: false, battery: 100 }
    }

    #[test]
    fn a_model_leaves_room_for_the_rest() {
        assert_eq!(local(means(18.0, 9.0), true), Some(Size::Middle));
        assert_eq!(local(means(18.0, 4.0), true), Some(Size::Small), "something large is open");
        assert_eq!(local(means(8.0, 5.0), true), Some(Size::Small));
        assert_eq!(local(means(4.0, 3.0), true), None);
    }

    #[test]
    fn a_battery_is_spared() {
        let away = |battery| Means { is_on_battery: true, battery, ..means(18.0, 9.0) };
        assert_eq!(local(away(80), true), Some(Size::Small));
        assert_eq!(local(away(10), true), None);
        assert_eq!(local(away(10), false), Some(Size::Middle));
    }
}
