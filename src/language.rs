//! The languages of the program. Every text that a person reads stands in the code in both of them.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Ukrainian = 1,
    English,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

impl Language {
    pub fn of_windows() -> Self {
        Self::by_id(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
    }

    /// The low ten bits name the language, the others say which country's variety it is.
    fn by_id(id: u16) -> Self {
        const RUSSIAN: u16 = 0x19;
        const UKRAINIAN: u16 = 0x22;
        match id & 0x3ff {
            UKRAINIAN | RUSSIAN => Self::Ukrainian,
            _ => Self::English,
        }
    }

    pub fn current() -> Self {
        match CURRENT.load(Ordering::Relaxed) {
            0 => Self::of_windows(),
            n if n == Self::Ukrainian as u8 => Self::Ukrainian,
            _ => Self::English,
        }
    }

    /// From now on the program speaks this language.
    pub fn apply(self) {
        CURRENT.store(self as u8, Ordering::Relaxed);
    }
}

pub fn tr(ukrainian: &'static str, english: &'static str) -> &'static str {
    match Language::current() {
        Language::Ukrainian => ukrainian,
        Language::English => english,
    }
}

/// `format!` with a Ukrainian and an English text.
macro_rules! say {
    ($ukrainian:literal, $english:literal $(, $value:expr)* $(,)?) => {
        match $crate::language::Language::current() {
            $crate::language::Language::Ukrainian => format!($ukrainian $(, $value)*),
            $crate::language::Language::English => format!($english $(, $value)*),
        }
    };
}
pub(crate) use say;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_windows_decides() {
        let by_id = Language::by_id;
        assert_eq!(by_id(0x0422), Language::Ukrainian);
        assert_eq!((by_id(0x0419), by_id(0x0819)), (Language::Ukrainian, Language::Ukrainian));
        assert_eq!((by_id(0x0409), by_id(0x0809)), (Language::English, Language::English));
        // Polish, Japanese and Belarusian.
        assert!([0x0415, 0x0411, 0x0423].iter().all(|&id| by_id(id) == Language::English));
    }
}
