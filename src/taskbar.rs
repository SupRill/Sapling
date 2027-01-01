use crate::runtime::{self, RuntimeState};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
    ABS_AUTOHIDE, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
    IsWindowVisible, ShowWindowAsync, SW_HIDE, SW_SHOW,
};

static RESTORE_NEEDED: AtomicBool = AtomicBool::new(false);
static HIDE_ENABLED: AtomicBool = AtomicBool::new(false);
/// The thread still putting the taskbar away. Every restore waits for it, so the restore always lands last.
static HIDING: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static PREV_TASKBAR_STATE: AtomicU32 = AtomicU32::new(0);
static LAST_REHIDE_LOG_MS: AtomicU64 = AtomicU64::new(0);
static APPBAR_HWNDS: [AtomicIsize; 4] = [
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
    AtomicIsize::new(0),
];

pub fn is_hide_enabled() -> bool {
    HIDE_ENABLED.load(Ordering::Acquire)
}

pub(crate) fn process_image_path(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = windows::Win32::Foundation::CloseHandle(h);
        if ok.is_ok() && size > 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }
}

fn process_image_path_lower(hwnd: HWND) -> Option<String> {
    process_image_path(hwnd).map(|path| path.to_ascii_lowercase())
}

fn is_explorer_window(hwnd: HWND) -> bool {
    process_image_path_lower(hwnd).is_some_and(|path| path.ends_with(r"\explorer.exe"))
}

pub fn find_explorer_taskbar() -> Option<HWND> {
    unsafe {
        let mut after = HWND::default();
        loop {
            match FindWindowExW(None, after, w!("Shell_TrayWnd"), None) {
                Ok(h) if !h.is_invalid() => {
                    if is_explorer_window(h) {
                        return Some(h);
                    }
                    after = h;
                }
                _ => break,
            }
        }
    }
    None
}

fn collect_all_taskbars() -> Vec<HWND> {
    collect_taskbars(false)
}

/// Whether Windows has put a taskbar back on screen.
pub fn is_taskbar_visible() -> bool {
    !collect_taskbars(true).is_empty()
}

fn collect_taskbars(visible_only: bool) -> Vec<HWND> {
    let mut list = Vec::new();
    unsafe {
        for cls in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = HWND::default();
            loop {
                match FindWindowExW(None, after, cls, None) {
                    Ok(h) if !h.is_invalid() => {
                        if (!visible_only || IsWindowVisible(h).as_bool()) && is_explorer_window(h) {
                            list.push(h);
                        }
                        after = h;
                    }
                    _ => break,
                }
            }
        }
    }
    list
}

fn save_runtime_snapshot(dirty: bool) {
    let mut hwnds = Vec::new();
    for slot in &APPBAR_HWNDS {
        let v = slot.load(Ordering::Acquire);
        if v != 0 {
            hwnds.push(v);
        }
    }
    let state = RuntimeState {
        dirty,
        pid: unsafe { GetCurrentProcessId() },
        prev_taskbar_state: PREV_TASKBAR_STATE.load(Ordering::Acquire),
        appbar_hwnds: hwnds,
    };
    runtime::save(&state);
}

pub fn record_appbar_hwnd(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    for slot in &APPBAR_HWNDS {
        if slot.load(Ordering::Acquire) == raw {
            return;
        }
    }
    for slot in &APPBAR_HWNDS {
        if slot
            .compare_exchange(0, raw, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            break;
        }
    }
    if RESTORE_NEEDED.load(Ordering::Acquire) {
        save_runtime_snapshot(true);
    }
}

pub fn unrecord_appbar_hwnd(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    for slot in &APPBAR_HWNDS {
        if slot.load(Ordering::Acquire) == raw {
            slot.store(0, Ordering::Release);
        }
    }
    if RESTORE_NEEDED.load(Ordering::Acquire) {
        save_runtime_snapshot(true);
    }
}

fn appbar_data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    }
}

pub fn register_appbar(hwnd: HWND, callback_msg: u32) {
    let mut abd = APPBARDATA {
        uCallbackMessage: callback_msg,
        ..appbar_data(hwnd)
    };
    unsafe {
        SHAppBarMessage(ABM_NEW, &mut abd);
    }
    record_appbar_hwnd(hwnd);
}

pub fn unregister_appbar(hwnd: HWND) {
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut appbar_data(hwnd));
    }
    unrecord_appbar_hwnd(hwnd);
}

pub fn position_appbar(hwnd: HWND, edge: u32, rect: RECT) -> RECT {
    let mut abd = APPBARDATA {
        uEdge: edge,
        rc: rect,
        ..appbar_data(hwnd)
    };
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        // Re-apply desired thickness after QUERYPOS adjusts the outer boundary.
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        match edge {
            1 => abd.rc.bottom = abd.rc.top + h, // ABE_TOP
            3 => abd.rc.top = abd.rc.bottom - h, // ABE_BOTTOM
            0 => abd.rc.right = abd.rc.left + w, // ABE_LEFT
            2 => abd.rc.left = abd.rc.right - w, // ABE_RIGHT
            _ => {}
        }
        SHAppBarMessage(ABM_SETPOS, &mut abd);
    }
    abd.rc
}

unsafe fn save_prev_taskbar_state(primary: HWND) {
    let prev = SHAppBarMessage(ABM_GETSTATE, &mut appbar_data(primary)) as u32;
    PREV_TASKBAR_STATE.store(prev, Ordering::Release);
}

unsafe fn set_taskbar_state(primary: HWND, state: u32) {
    let mut abd = APPBARDATA {
        lParam: LPARAM(state as isize),
        ..appbar_data(primary)
    };
    SHAppBarMessage(ABM_SETSTATE, &mut abd);
}

pub fn wait_until_hidden() {
    let hiding = HIDING.lock().ok().and_then(|mut h| h.take());
    if let Some(h) = hiding.filter(|h| h.thread().id() != thread::current().id()) {
        let _ = h.join();
    }
}

pub fn hide() {
    wait_until_hidden();
    HIDE_ENABLED.store(true, Ordering::Release);
    let Some(primary) = find_explorer_taskbar() else {
        log::warn!("Shell_TrayWnd not found when hiding taskbar");
        return;
    };

    unsafe {
        if !RESTORE_NEEDED.load(Ordering::Acquire) {
            save_prev_taskbar_state(primary);
        }

        RESTORE_NEEDED.store(true, Ordering::SeqCst);
        save_runtime_snapshot(true);
    }

    let raw = primary.0 as isize;
    let finish = move || unsafe {
        if (PREV_TASKBAR_STATE.load(Ordering::Acquire) & ABS_AUTOHIDE) == 0 {
            set_taskbar_state(HWND(raw as *mut core::ffi::c_void), ABS_AUTOHIDE);
        }

        for tb in collect_all_taskbars() {
            let _ = ShowWindowAsync(tb, SW_HIDE);
        }
        log::info!("Taskbar hidden");
    };
    // Explorer takes about 440 ms to answer, which would hold up the menu bar.
    match thread::Builder::new().name("hide-taskbar".into()).spawn(finish) {
        Ok(h) => {
            if let Ok(mut hiding) = HIDING.lock() {
                *hiding = Some(h);
            }
        }
        Err(_) => finish(),
    }
}

pub fn rehide_only() {
    if !HIDE_ENABLED.load(Ordering::Acquire) {
        return;
    }
    unsafe {
        let taskbars = collect_taskbars(true);
        if !taskbars.is_empty() && !RESTORE_NEEDED.load(Ordering::Acquire) {
            if let Some(primary) = find_explorer_taskbar() {
                save_prev_taskbar_state(primary);
            }
            RESTORE_NEEDED.store(true, Ordering::SeqCst);
            save_runtime_snapshot(true);
        }
        let mut hid_any = false;
        for tb in taskbars {
            if IsWindowVisible(tb).as_bool() {
                let _ = ShowWindowAsync(tb, SW_HIDE);
                hid_any = true;
            }
        }
        if hid_any {
            let now = GetTickCount64();
            let last = LAST_REHIDE_LOG_MS.load(Ordering::Relaxed);
            if last == 0 || now.saturating_sub(last) >= 60_000 {
                LAST_REHIDE_LOG_MS.store(now, Ordering::Relaxed);
                log::info!("Re-hid visible taskbar");
            }
        }
    }
}

unsafe fn remove_all_appbars(hwnds: &[isize]) {
    for &raw in hwnds {
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            SHAppBarMessage(ABM_REMOVE, &mut appbar_data(hwnd));
        }
    }
}

unsafe fn restore_taskbars_state_and_show(prev_state: u32) {
    wait_until_hidden();
    if let Some(primary) = find_explorer_taskbar() {
        set_taskbar_state(primary, prev_state);
    }

    for tb in collect_all_taskbars() {
        let _ = ShowWindowAsync(tb, SW_SHOW);
    }
}

/// Restores only the Windows taskbar visibility/autohide state, keeping Sapling's AppBars registered.
pub fn restore_taskbar_only() {
    HIDE_ENABLED.store(false, Ordering::Release);
    if !RESTORE_NEEDED.swap(false, Ordering::SeqCst) {
        return;
    }

    let prev = PREV_TASKBAR_STATE.load(Ordering::Acquire);
    unsafe {
        restore_taskbars_state_and_show(prev);
    }
    save_runtime_snapshot(false);
}

/// Idempotent emergency restore safe to call from crash/panic/console handlers.
pub fn emergency_restore() {
    HIDE_ENABLED.store(false, Ordering::Release);
    if !RESTORE_NEEDED.swap(false, Ordering::SeqCst) {
        return;
    }

    let mut hwnds = [0isize; 4];
    for (dst, slot) in hwnds.iter_mut().zip(&APPBAR_HWNDS) {
        *dst = slot.swap(0, Ordering::AcqRel);
    }

    unsafe {
        remove_all_appbars(&hwnds);
        restore_taskbars_state_and_show(PREV_TASKBAR_STATE.load(Ordering::Acquire));
    }

    save_runtime_snapshot(false);
}

fn restore_runtime_impl(expected_pid: Option<u32>, force: bool) -> bool {
    let state = runtime::load();
    if !force && !state.dirty {
        return false;
    }
    if let Some(pid) = expected_pid {
        if state.pid != pid {
            log::info!(
                "Skipping watchdog restore for pid {pid}; runtime.json belongs to pid {}",
                state.pid
            );
            return false;
        }
    }

    let prev_state = if state.dirty {
        state.prev_taskbar_state
    } else {
        0
    };

    unsafe {
        remove_all_appbars(&state.appbar_hwnds);
        restore_taskbars_state_and_show(prev_state);
    }

    runtime::save(&RuntimeState {
        dirty: false,
        pid: state.pid,
        prev_taskbar_state: prev_state,
        appbar_hwnds: Vec::new(),
    });
    true
}

/// Restores taskbar state from `runtime.json` if `dirty` is true (used at startup).
pub fn restore_from_runtime_file() -> bool {
    restore_runtime_impl(None, false)
}

/// Restores taskbar state from `runtime.json` only if dirty and owned by `pid` (used by `--watchdog`).
pub fn restore_from_runtime_file_for_pid(pid: u32) -> bool {
    restore_runtime_impl(Some(pid), false)
}

/// Force-restores taskbar visibility and non-autohide state even if `runtime.json` is missing, clean, or corrupt.
pub fn force_restore() -> bool {
    restore_runtime_impl(None, true)
}

pub fn is_taskbar_hwnd(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let cls = String::from_utf16_lossy(&buf[..len as usize]);
    (cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd") && is_explorer_window(hwnd)
}

/// Returns true if the foreground window belongs to Windows Start Menu or Search UI.
pub fn is_start_or_search_foreground() -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_invalid() {
        return false;
    }
    let mut cls_buf = [0u16; 128];
    let cls_len = unsafe { GetClassNameW(fg, &mut cls_buf) };
    if cls_len > 0 {
        let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
        if cls == "Windows.UI.Core.CoreWindow" {
            return true;
        }
    }
    process_image_path_lower(fg).is_some_and(|path| {
        path.ends_with(r"\startmenuexperiencehost.exe") || path.ends_with(r"\searchhost.exe")
    })
}
