//! Reads the Windows notification list for the calendar flyout.
use crate::msg::WM_APP_NOTIFICATIONS_UPDATED;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{NotificationKinds, UserNotification};

const MAX_ITEMS: usize = 30;
const TICKS_PER_SEC: i64 = 10_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Windows FILETIME ticks (UTC).
    pub time: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Notices {
    Loading,
    Denied,
    Failed,
    Ready(Vec<Notice>),
}

static CORE: AtomicIsize = AtomicIsize::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Notices> = Mutex::new(Notices::Loading);

pub fn init(core_hwnd: HWND) {
    CORE.store(core_hwnd.0 as isize, Ordering::Release);
}

pub fn snapshot() -> Notices {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Reloads the list on a background thread, then posts `WM_APP_NOTIFICATIONS_UPDATED`.
pub fn refresh() {
    run(false);
}

/// Removes every notification from Windows, then reloads.
pub fn clear_all() {
    run(true);
}

fn run(clear: bool) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let next = load(clear).unwrap_or_else(|e| {
                log::warn!("Reading notifications failed: {e}");
                Notices::Failed
            });
            let changed = {
                let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
                let changed = *st != next;
                *st = next;
                changed
            };
            BUSY.store(false, Ordering::Release);
            if changed {
                unsafe {
                    let _ = PostMessageW(
                        HWND(CORE.load(Ordering::Acquire) as *mut _),
                        WM_APP_NOTIFICATIONS_UPDATED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        });
    if spawned.is_err() {
        BUSY.store(false, Ordering::Release);
    }
}

fn load(clear: bool) -> windows::core::Result<Notices> {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let hub = UserNotificationListener::Current()?;
    if hub.RequestAccessAsync()?.get()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(Notices::Denied);
    }
    if clear {
        hub.ClearNotifications()?;
        return Ok(Notices::Ready(Vec::new()));
    }
    let mut items: Vec<Notice> = hub
        .GetNotificationsAsync(NotificationKinds::Toast)?
        .get()?
        .into_iter()
        .filter_map(|n| read_one(&n).ok())
        .collect();
    items.sort_by_key(|n| std::cmp::Reverse(n.time));
    items.truncate(MAX_ITEMS);
    Ok(Notices::Ready(items))
}

fn read_one(n: &UserNotification) -> windows::core::Result<Notice> {
    // Some senders have no app details, so fall back to a plain name.
    let info = n.AppInfo();
    let app = info
        .as_ref()
        .ok()
        .and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "App".to_string());
    let aumid = info
        .ok()
        .and_then(|i| i.AppUserModelId().ok())
        .map(|s| s.to_string())
        .unwrap_or_default();
    let mut lines = n
        .Notification()?
        .Visual()?
        .GetBinding(&HSTRING::from("ToastGeneric"))?
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|t| t.to_string().split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty());
    Ok(Notice {
        app,
        aumid,
        title: lines.next().unwrap_or_default(),
        body: lines.next().unwrap_or_default(),
        time: n.CreationTime()?.UniversalTime,
    })
}

/// The current time in the same unit as `Notice::time`.
pub fn now() -> i64 {
    const UNIX_EPOCH_SECS: i64 = 11_644_473_600;
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    (unix + UNIX_EPOCH_SECS) * TICKS_PER_SEC
}

/// Short age label such as `now`, `5m`, `3h` or `2d`.
pub fn age_label(time: i64, now: i64) -> String {
    match (now - time).max(0) / TICKS_PER_SEC / 60 {
        0 => "now".to_string(),
        m if m < 60 => format!("{m}m"),
        m if m < 60 * 24 => format!("{}h", m / 60),
        m => format!("{}d", m / (60 * 24)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_label_picks_the_largest_unit() {
        let at = |secs: i64| age_label(0, secs * TICKS_PER_SEC);
        assert_eq!(at(-5), "now");
        assert_eq!(at(59), "now");
        assert_eq!(at(60), "1m");
        assert_eq!(at(3_599), "59m");
        assert_eq!(at(3_600), "1h");
        assert_eq!(at(86_400 * 2), "2d");
    }
}
