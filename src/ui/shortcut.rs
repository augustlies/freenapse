use std::cell::RefCell;
use std::ptr;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::{modifier_names, usage_name};
use crate::player::vk_usage;

pub const WM_SHORTCUT_INPUT: u32 = WM_APP + 12;
pub const PRESETS: [(&str, &str); 3] = [("Copy · Ctrl+C", "ctrl+c"), ("Paste · Ctrl+V", "ctrl+v"), ("Screenshot · Win+Shift+S", "shift+win+s")];

thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

struct Capture {
    hwnd: HWND,
    hook: HHOOK,
    target: String,
    keys: Keys,
}

#[derive(Default)]
struct Keys {
    held: Vec<u16>,
    result: Option<(u8, String)>,
}

impl Keys {
    fn modifiers(&self) -> u8 {
        self.held.iter().filter_map(|vk| vk_usage(*vk)).filter(|usage| (0xe0..=0xe7).contains(usage)).fold(0, |bits, usage| bits | 1 << (usage - 0xe0))
    }

    fn input(&mut self, vk: u16, up: bool) -> bool {
        if up {
            if let Some(i) = self.held.iter().position(|key| *key == vk) {
                self.held.swap_remove(i);
            } else if vk == VK_SNAPSHOT && self.result.is_none() {
                // Some keyboards send Print Screen only on release.
                self.result = Some((self.modifiers(), "printscreen".into()));
            } else {
                return false;
            }
        } else if !self.held.contains(&vk) {
            self.held.push(vk);
            if self.result.is_none() {
                if let Some(name) = vk_usage(vk).and_then(usage_name) {
                    self.result = Some((self.modifiers(), name));
                }
            }
        }
        true
    }
}

pub unsafe fn start(hwnd: HWND, target: String) -> bool {
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), GetModuleHandleW(ptr::null()), 0) };
    if hook == 0 {
        return false;
    }
    CAPTURE.with_borrow_mut(|capture| *capture = Some(Capture { hwnd, hook, target, keys: Keys::default() }));
    true
}

pub fn stop(hwnd: HWND) -> bool {
    let old = CAPTURE.with_borrow_mut(|slot| slot.take_if(|capture| capture.hwnd == hwnd));
    if let Some(capture) = old {
        unsafe { UnhookWindowsHookEx(capture.hook) };
        true
    } else {
        false
    }
}

pub fn preview(hwnd: HWND) -> Option<String> {
    CAPTURE.with_borrow(|slot| {
        let capture = slot.as_ref().filter(|capture| capture.hwnd == hwnd)?;
        Some(match &capture.keys.result {
            Some((modifiers, name)) => display(&combination(*modifiers, name)),
            None => display(&modifier_names(capture.keys.modifiers()).join("+")),
        })
    })
}

pub fn finished(hwnd: HWND) -> Option<(String, String)> {
    let result = CAPTURE.with_borrow(|slot| {
        let capture = slot.as_ref().filter(|capture| capture.hwnd == hwnd && capture.keys.held.is_empty())?;
        let (modifiers, name) = capture.keys.result.as_ref()?;
        Some((capture.target.clone(), combination(*modifiers, name)))
    })?;
    stop(hwnd);
    Some(result)
}

fn combination(modifiers: u8, name: &str) -> String {
    let mut names = modifier_names(modifiers);
    names.push(name.to_string());
    names.join("+")
}

pub fn display(names: &str) -> String {
    names
        .split('+')
        .map(|name| match name.trim().to_ascii_lowercase().as_str() {
            "rctrl" => "Right Ctrl".to_string(),
            "rshift" => "Right Shift".to_string(),
            "ralt" => "Right Alt".to_string(),
            "rwin" => "Right Win".to_string(),
            "gui" | "lwin" => "Win".to_string(),
            "lctrl" => "Ctrl".to_string(),
            "lshift" => "Shift".to_string(),
            "lalt" => "Alt".to_string(),
            "printscreen" => "Print Screen".to_string(),
            "pageup" => "Page Up".to_string(),
            "pagedown" => "Page Down".to_string(),
            "capslock" => "Caps Lock".to_string(),
            "backspace" => "Backspace".to_string(),
            name if name.len() == 1 || name.starts_with('f') => name.to_ascii_uppercase(),
            name => {
                let mut chars = name.chars();
                chars.next().map_or_else(String::new, |first| first.to_ascii_uppercase().to_string() + chars.as_str())
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let foreground = unsafe { GetForegroundWindow() };
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let vk = event.vkCode as u16;
        let up = matches!(wparam as u32, WM_KEYUP | WM_SYSKEYUP);
        let consumed = CAPTURE.with_borrow_mut(|slot| {
            let Some(capture) = slot.as_mut().filter(|capture| capture.hwnd == foreground) else { return false };
            let consumed = capture.keys.input(vk, up);
            if consumed {
                unsafe { PostMessageW(capture.hwnd, WM_SHORTCUT_INPUT, 0, 0) };
            }
            consumed
        });
        if consumed {
            return 1;
        }
    }
    unsafe { CallNextHookEx(0, code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_button;
    use crate::device::ButtonFunction;

    #[test]
    fn captures_shortcuts_with_modifiers_and_waits_for_key_release() {
        for (modifiers, vk, expected) in [
            (&[VK_LCONTROL][..], b'C' as u16, "ctrl+c"),
            (&[VK_LCONTROL][..], b'V' as u16, "ctrl+v"),
            (&[VK_LWIN, VK_LSHIFT][..], b'S' as u16, "shift+win+s"),
            (&[VK_RCONTROL, VK_LMENU][..], VK_TAB, "alt+rctrl+tab"),
        ] {
            let mut keys = Keys::default();
            for &modifier in modifiers {
                assert!(keys.input(modifier, false));
                assert!(keys.result.is_none());
            }
            assert!(keys.input(vk, false));
            assert!(keys.input(vk, false)); // Repeat.
            assert!(keys.input(vk, true));
            assert!(!keys.held.is_empty());
            for &modifier in modifiers {
                assert!(keys.input(modifier, true));
            }
            assert!(keys.held.is_empty());
            let (mask, name) = keys.result.unwrap();
            assert_eq!(combination(mask, &name), expected);
        }
    }

    #[test]
    fn shortcut_labels_keep_modifier_names_readable() {
        assert_eq!(display("ctrl+shift+c"), "Ctrl + Shift + C");
        assert_eq!(display("win+shift+s"), "Win + Shift + S");
        assert_eq!(display("alt+rctrl+pageup"), "Alt + Right Ctrl + Page Up");
        assert_eq!(display("printscreen"), "Print Screen");
    }

    #[test]
    fn presets_use_onboard_keyboard_assignments() {
        for ((_, spec), (mask, usage)) in PRESETS.into_iter().zip([(1, 0x06), (1, 0x19), (0x0a, 0x16)]) {
            assert_eq!(parse_button(&format!("key:{spec}")), Ok(Some(ButtonFunction::key(mask, usage))));
        }
    }
}
