//! Motion (plan 8). Task 1: tokens, curves, the setting and the OS switch. Pure.
pub mod curve;
pub mod driver;
pub mod events;
pub mod fx;
pub mod os;
pub mod tokens;

pub use driver::{Motion, Token};
pub use events::MotionEvent;

/// The `motion` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MotionSetting {
    /// Follow the OS reduce-motion switch.
    #[default]
    System,
    Full,
    Reduced,
    Off,
}

impl MotionSetting {
    pub fn id(self) -> &'static str {
        match self {
            MotionSetting::System => "system",
            MotionSetting::Full => "full",
            MotionSetting::Reduced => "reduced",
            MotionSetting::Off => "off",
        }
    }

    pub fn from_id(s: &str) -> Option<MotionSetting> {
        match s {
            "system" => Some(MotionSetting::System),
            "full" => Some(MotionSetting::Full),
            "reduced" => Some(MotionSetting::Reduced),
            "off" => Some(MotionSetting::Off),
            _ => None,
        }
    }
}

/// What the app does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Full,
    Reduced,
    Off,
}

/// The effective level for a setting and the OS switch.
pub fn level(setting: MotionSetting, os_reduced: bool) -> Level {
    match setting {
        MotionSetting::Full => Level::Full,
        MotionSetting::Reduced => Level::Reduced,
        MotionSetting::Off => Level::Off,
        MotionSetting::System if os_reduced => Level::Reduced,
        MotionSetting::System => Level::Full,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use en_ext::Preset;

    #[test]
    fn level_matrix() {
        use Level as L;
        use MotionSetting as S;
        for (s, os, want) in [
            (S::System, false, L::Full),
            (S::System, true, L::Reduced),
            (S::Full, false, L::Full),
            (S::Full, true, L::Full),
            (S::Reduced, false, L::Reduced),
            (S::Reduced, true, L::Reduced),
            (S::Off, false, L::Off),
            (S::Off, true, L::Off),
        ] {
            assert_eq!(level(s, os), want, "{s:?} os_reduced={os}");
        }
    }

    #[test]
    fn motion_toggle_command_registered() {
        let c = en_ext::command("app::motion_reduce_toggle").expect("registered");
        assert_eq!(c.name, "motion-reduce-toggle");
        assert!(c.in_mx);
        assert!(!c.description.is_empty());
        assert!(c.menu.is_some(), "has a menu place");
        for p in Preset::ALL {
            assert!(en_ext::bindings(p).iter().all(|b| b.command != c.id), "{p:?}: no key");
        }
    }
}
