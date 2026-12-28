use std::collections::BTreeMap;
use std::fmt;

use decimal::Decimal;
use serde::{Deserialize, Serialize};

/// The settings of a tool as text, by the id of their [`Field`]. Forms, stored settings and the command line use them;
/// what is missing has its usual value.
pub type Setup = BTreeMap<String, String>;

/// What a number measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Nothing, it is a plain number.
    None,
    /// Units of a part.
    Length,
    /// Degrees.
    Angle,
    /// Hundredths.
    Percent,
}

/// One of several possible values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Its name in a [`Setup`].
    pub id: &'static str,
    /// What people read.
    pub label: &'static str,
}

/// Which values a setting can have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A number between two others.
    Number {
        /// The smallest one.
        least: Decimal,
        /// The largest one.
        most: Decimal,
        /// What it measures.
        unit: Unit,
    },
    /// Yes or no.
    Switch,
    /// One of these.
    Choice(&'static [Choice]),
    /// Any words.
    Text,
}

/// What there is to know about a setting in order to show and change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// Its name in a [`Setup`].
    pub id: &'static str,
    /// What people read.
    pub label: &'static str,
    /// What it does, if the label can't say it.
    pub help: &'static str,
    /// Which values it can have.
    pub kind: Kind,
}

/// The settings of a tool. Made by [`settings!`](crate::settings::settings).
pub trait Settings: Default {
    /// What can be set, in the order in which people see it.
    const FIELDS: &'static [Field];

    /// All values as text.
    fn write(&self) -> Setup;

    /// The settings that a text describes.
    fn read(setup: &Setup) -> Result<Self, WrongSetting>;
}

/// A setting that doesn't exist or can't have this value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrongSetting {
    /// The name that was used.
    pub id: String,
}

impl fmt::Display for WrongSetting {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "the setting {} doesn't exist or can't have this value", self.id)
    }
}

impl std::error::Error for WrongSetting {}

/// A type that a setting can have.
pub trait SettingValue: Sized {
    /// Its text.
    fn write(&self) -> String;
    /// The value that a text describes, if this kind of setting can have it.
    fn read(text: &str, kind: &Kind) -> Option<Self>;
}

impl SettingValue for Decimal {
    fn write(&self) -> String {
        self.stripped().to_string()
    }

    fn read(text: &str, kind: &Kind) -> Option<Self> {
        let value = decimal::evaluate(text, &|_| None).ok()?;
        matches!(kind, Kind::Number { least, most, .. } if (*least..=*most).contains(&value)).then_some(value)
    }
}

impl SettingValue for bool {
    fn write(&self) -> String {
        self.to_string()
    }

    fn read(text: &str, _: &Kind) -> Option<Self> {
        text.parse().ok()
    }
}

impl SettingValue for String {
    fn write(&self) -> String {
        self.clone()
    }

    /// Every text on one line is fine. For one of several values, those are only the usual ones.
    fn read(text: &str, _: &Kind) -> Option<Self> {
        (!text.contains(char::is_control)).then(|| text.to_owned())
    }
}

/// Numbers that need no exactness.
macro_rules! rough {
    ($($number:ty),*) => {
        $(impl SettingValue for $number {
            fn write(&self) -> String {
                self.to_string()
            }

            fn read(text: &str, kind: &Kind) -> Option<Self> {
                match kind {
                    Kind::Choice(choices) if !choices.iter().any(|choice| choice.id == text) => None,
                    Kind::Choice(_) => text.parse().ok(),
                    _ => <Decimal as SettingValue>::read(text, kind)?.to_string().parse().ok(),
                }
            }
        })*
    };
}
rough!(u8, f64);

/// Defines settings with their usual values: `name: Type = value, "Label", kind, "help";`.
macro_rules! settings {
    ($(#[$about:meta])* pub struct $name:ident {
        $($(#[$doc:meta])* $field:ident: $type:ty = $value:expr, $label:literal, $kind:expr, $help:literal;)*
    }) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq)]
        pub struct $name { $($(#[$doc])* pub $field: $type,)* }

        impl Default for $name {
            fn default() -> Self {
                Self { $($field: $value,)* }
            }
        }

        impl $crate::settings::Settings for $name {
            const FIELDS: &'static [$crate::settings::Field] =
                &[$($crate::settings::Field { id: stringify!($field), label: $label, help: $help, kind: $kind },)*];

            fn write(&self) -> $crate::settings::Setup {
                use $crate::settings::SettingValue;
                [$((stringify!($field).to_owned(), self.$field.write()),)*].into()
            }

            fn read(setup: &$crate::settings::Setup) -> Result<Self, $crate::settings::WrongSetting> {
                let mut settings = Self::default();
                for (id, text) in setup {
                    match id.as_str() {
                        $(stringify!($field) => {
                            settings.$field = $crate::settings::SettingValue::read(text, &$kind)
                                .ok_or_else(|| $crate::settings::WrongSetting { id: id.clone() })?;
                        })*
                        _ => return Err($crate::settings::WrongSetting { id: id.clone() }),
                    }
                }
                Ok(settings)
            }
        }
    };
}
pub(crate) use settings;

/// Defines a setting that is one of several values: `Value = "id", "Label";`.
#[macro_export]
macro_rules! choice {
    ($(#[$about:meta])* pub enum $name:ident { $($(#[$doc:meta])* $value:ident = $id:literal, $label:literal;)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($(#[$doc])* $value,)* }

        impl $name {
            /// The kind of a setting with this type.
            pub const KIND: $crate::Kind = $crate::Kind::Choice(
                &[$($crate::Choice { id: $id, label: $label },)*]
            );
        }

        impl $crate::SettingValue for $name {
            fn write(&self) -> String {
                match self { $(Self::$value => $id,)* }.to_owned()
            }

            fn read(text: &str, _: &$crate::Kind) -> Option<Self> {
                match text { $($id => Some(Self::$value),)* _ => None }
            }
        }
    };
}
pub(crate) use choice;
