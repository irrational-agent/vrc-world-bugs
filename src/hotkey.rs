//! The key that takes a picture. It belongs to this program only while the game is in front, so in other programs it
//! keeps its usual meaning.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, SetTimer, WM_HOTKEY, WM_TIMER};

use crate::game;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// A Windows virtual-key code.
    pub key: u8,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self { ctrl: false, alt: false, shift: false, key: F1 + 8 }
    }
}

const F1: u8 = 0x70;

impl Hotkey {
    /// The keys that can be chosen: F1 to F24, letters and digits. A letter alone would be taken away from the chat
    /// of the game, so it needs Ctrl or Alt.
    pub fn new(ctrl: bool, alt: bool, shift: bool, name: &str) -> Option<Self> {
        let key = match name.as_bytes() {
            [c @ (b'A'..=b'Z' | b'0'..=b'9')] => (ctrl || alt).then_some(*c)?,
            [b'F', ..] => F1 + name[1..].parse::<u8>().ok().filter(|n| (1..=24).contains(n))? - 1,
            _ => return None,
        };
        Some(Self { ctrl, alt, shift, key })
    }

    pub fn name(self) -> String {
        let key = match self.key {
            F1..=0x87 => format!("F{}", self.key - F1 + 1),
            key => char::from(key).to_string(),
        };
        let parts = [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")];
        parts.iter().filter(|(on, _)| *on).map(|(_, name)| *name).chain([key.as_str()]).collect()
    }

    fn modifiers(self) -> HOT_KEY_MODIFIERS {
        let parts = [(self.ctrl, MOD_CONTROL), (self.alt, MOD_ALT), (self.shift, MOD_SHIFT)];
        parts.iter().filter(|(on, _)| *on).fold(MOD_NOREPEAT, |all, (_, one)| all | *one)
    }

    fn pack(self) -> u32 {
        u32::from_le_bytes([self.key, self.ctrl as u8, self.alt as u8, self.shift as u8])
    }

    fn unpack(packed: u32) -> Self {
        let [key, ctrl, alt, shift] = packed.to_le_bytes();
        Self { key, ctrl: ctrl != 0, alt: alt != 0, shift: shift != 0 }
    }
}

/// The key that is in use now. It can be changed at any time.
#[derive(Clone)]
pub struct Current(Arc<AtomicU32>);

impl Current {
    pub fn set(&self, hotkey: Hotkey) {
        self.0.store(hotkey.pack(), Ordering::Release);
    }

    fn get(&self) -> Hotkey {
        Hotkey::unpack(self.0.load(Ordering::Acquire))
    }
}

pub enum Signal {
    /// The key was pressed in this window of the game.
    Pressed(isize),
    /// Another program holds the key.
    Taken(Hotkey),
}

/// Watches for the key on a thread of its own.
pub fn listen(exe: String, first: Hotkey, signal: impl Fn(Signal) + Send + 'static) -> Current {
    const ID: i32 = 1;
    const LOOK_EVERY_MS: u32 = 200;
    let current = Current(Arc::new(AtomicU32::new(first.pack())));
    let wanted = current.clone();
    std::thread::spawn(move || {
        let mut held: Option<Hotkey> = None;
        let mut refused: Option<Hotkey> = None;
        let mut message = MSG::default();
        unsafe {
            SetTimer(None, 0, LOOK_EVERY_MS, None);
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let front = game::in_front(&exe);
                match message.message {
                    WM_HOTKEY => {
                        if let Some(window) = front {
                            signal(Signal::Pressed(window.0 as isize));
                        }
                    }
                    WM_TIMER => {
                        let wanted = front.is_some().then(|| wanted.get());
                        if held.is_some() && held != wanted {
                            let _ = UnregisterHotKey(None, ID);
                            held = None;
                        }
                        if refused != wanted {
                            refused = None;
                        }
                        if let Some(key) = wanted.filter(|key| held != Some(*key)) {
                            if RegisterHotKey(None, ID, key.modifiers(), key.key as u32).is_ok() {
                                held = Some(key);
                                refused = None;
                            } else if refused != Some(key) {
                                refused = Some(key);
                                signal(Signal::Taken(key));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    });
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(Hotkey::default().name(), "F9");
        let key = Hotkey::new(true, false, true, "B").unwrap();
        assert_eq!(key.name(), "Ctrl+Shift+B");
        assert_eq!(Hotkey::unpack(key.pack()), key);
        assert_eq!(Hotkey::new(false, false, false, "F12").unwrap().name(), "F12");
        assert_eq!(Hotkey::new(false, true, false, "7").unwrap().name(), "Alt+7");
        for (ctrl, name) in [(false, "B"), (true, "Space"), (true, "F25"), (true, "F"), (true, "")] {
            let expected = (ctrl && name == "F").then_some("Ctrl+F".to_owned());
            assert_eq!(Hotkey::new(ctrl, false, false, name).map(Hotkey::name), expected, "{name}");
        }
    }
}
