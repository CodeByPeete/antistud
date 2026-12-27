use serde::{Deserialize, Serialize};
use tools::{Choice, Kind, SettingValue};

/// Which colours the page has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Light or dark, as everything else on the device.
    #[default]
    System,
    /// Dark letters on white.
    Light,
    /// White letters on black.
    Dark,
    /// The colours of the theme with this name.
    Dracula,
}

impl Appearance {
    const ALL: [Self; 4] = [Self::System, Self::Light, Self::Dark, Self::Dracula];

    /// The setting for it.
    pub(super) const KIND: Kind = Kind::Choice(&[
        Choice { id: "system", label: "Like the device" },
        Choice { id: "light", label: "Light" },
        Choice { id: "dark", label: "Dark" },
        Choice { id: "dracula", label: "Dracula" },
    ]);

    /// Its lasting name.
    pub const fn id(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Dracula => "dracula",
        }
    }
}

impl SettingValue for Appearance {
    fn write(&self) -> String {
        self.id().to_owned()
    }

    fn read(text: &str, _: &Kind) -> Option<Self> {
        Self::ALL.into_iter().find(|appearance| appearance.id() == text)
    }
}
