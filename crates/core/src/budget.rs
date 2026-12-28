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

/// The one of the downloaded models that leaves the computer usable: the largest, or the smallest on battery. `None` when even
/// that would hurt.
pub fn local(means: Means, saves_power: bool, ready: &[Size]) -> Option<Size> {
    let is_saving = saves_power && means.is_on_battery;
    if is_saving && means.battery <= 15 {
        return None;
    }
    let small_first = [Size::Small, Size::Middle].into_iter().filter(|s| ready.contains(s));
    let mut fitting = small_first.clone().filter(|s| s.needs() <= means.memory / 4.0 && s.needs() <= means.free * 0.7);
    let best = if is_saving { fitting.next() } else { fitting.next_back() };
    // Better a tight fit than none.
    best.or_else(|| small_first.clone().find(|s| s.needs() < means.memory / 2.0 && s.needs() <= means.free))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: &[Size] = &[Size::Small, Size::Middle];

    fn means(memory: f64, free: f64) -> Means {
        Means { memory, free, is_on_battery: false, battery: 100 }
    }

    #[test]
    fn a_model_leaves_room_for_the_rest() {
        assert_eq!(local(means(18.0, 9.0), true, BOTH), Some(Size::Middle));
        assert_eq!(local(means(18.0, 4.0), true, BOTH), Some(Size::Small), "something large is open");
        assert_eq!(local(means(8.0, 5.0), true, BOTH), Some(Size::Small));
        assert_eq!(local(means(4.0, 3.0), true, BOTH), None);
    }

    #[test]
    fn a_battery_is_spared() {
        let away = |battery| Means { is_on_battery: true, battery, ..means(18.0, 9.0) };
        assert_eq!(local(away(80), true, BOTH), Some(Size::Small));
        assert_eq!(local(away(10), true, BOTH), None);
        assert_eq!(local(away(10), false, BOTH), Some(Size::Middle));
    }

    #[test]
    fn the_only_model_is_used_if_it_can_be() {
        let away = Means { is_on_battery: true, battery: 80, ..means(18.0, 9.0) };
        assert_eq!(local(away, true, &[Size::Middle]), Some(Size::Middle));
        assert_eq!(local(means(18.0, 4.9), true, &[Size::Middle]), Some(Size::Middle), "a busy computer");
        assert_eq!(local(means(18.0, 3.0), true, &[Size::Middle]), None);
        assert_eq!(local(means(18.0, 9.0), true, &[]), None);
    }
}
