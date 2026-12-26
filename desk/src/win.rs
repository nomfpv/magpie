//! The few things asked of Windows itself: one magpie at a time, the icon in the tray, starting with Windows,
//! and whether somebody is in a game right now.

use futures::channel::mpsc::UnboundedSender;

/// What comes from outside the window.
pub enum Call {
    Show,
    Quit,
}

#[cfg(windows)]
pub use here::*;

#[cfg(windows)]
mod here {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
    use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, WAIT_OBJECT_0};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW};
    use windows::Win32::System::Threading::{CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject};
    use windows::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState, SetCurrentProcessExplicitAppUserModelID};
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    use windows::core::{HSTRING, PCWSTR, w};

    const DOOR: PCWSTR = w!("Local\\magpie-desk-show");

    /// True: another magpie runs and was asked to come to the front.
    pub fn already_here() -> bool {
        unsafe {
            let Ok(door) = OpenEventW(EVENT_MODIFY_STATE, false, DOOR) else { return false };
            // it may put itself in front, because the person started us just now
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let rang = SetEvent(door).is_ok();
            let _ = CloseHandle(door);
            rang
        }
    }

    /// Listens for a second start.
    pub fn listen(calls: UnboundedSender<Call>) {
        std::thread::spawn(move || unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(w!("nomfpv.magpie"));
            let Ok(door) = CreateEventW(None, false, false, DOOR) else { return };
            while WaitForSingleObject(door, INFINITE) == WAIT_OBJECT_0 {
                if calls.unbounded_send(Call::Show).is_err() {
                    break;
                }
            }
        });
    }

    /// The icon beside the clock. None while there is no tray to put it in.
    pub fn tray(calls: UnboundedSender<Call>) -> Option<TrayIcon> {
        let icon = Icon::from_rgba(include_bytes!("../assets/tray.rgba").to_vec(), 32, 32).ok()?;
        let menu = Menu::new();
        let (open, quit) = (MenuItem::with_id("open", "magpie öffnen", true, None), MenuItem::with_id("quit", "Beenden", true, None));
        menu.append(&open).ok()?;
        menu.append(&quit).ok()?;
        let clicks = calls.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = clicks.unbounded_send(Call::Show);
            }
        }));
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let _ = calls.unbounded_send(if e.id().as_ref() == "quit" { Call::Quit } else { Call::Show });
        })));
        TrayIconBuilder::new().with_icon(icon).with_tooltip("magpie").with_menu(Box::new(menu)).with_menu_on_left_click(false).build().ok()
    }

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: PCWSTR = w!("magpie");

    pub fn starts_with_windows() -> bool {
        unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
    }

    pub fn start_with_windows(on: bool) -> bool {
        unsafe {
            if !on {
                return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) == ERROR_SUCCESS;
            }
            let Ok(exe) = std::env::current_exe() else { return false };
            let line = HSTRING::from(format!("\"{}\" --tray", exe.display()));
            let bytes = (line.len() as u32 + 1) * 2;
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(line.as_ptr().cast()), bytes) == ERROR_SUCCESS
        }
    }

    /// A game, a film or a talk fills the screen: nothing may pop up.
    pub fn busy() -> bool {
        unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE)
    }
}

#[cfg(not(windows))]
mod there {
    use super::*;
    pub fn already_here() -> bool {
        false
    }
    pub fn listen(_: UnboundedSender<Call>) {}
    pub fn tray(_: UnboundedSender<Call>) -> Option<()> {
        None
    }
    pub fn starts_with_windows() -> bool {
        false
    }
    pub fn start_with_windows(_: bool) -> bool {
        false
    }
    pub fn busy() -> bool {
        false
    }
}
#[cfg(not(windows))]
pub use there::*;
