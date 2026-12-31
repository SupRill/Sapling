use crate::activate;
use crate::browser_profiles::{self, DockProfileResolution};
use crate::config::Config;
use crate::gfx::icons;
use crate::gfx::layered::{primary_monitor_info, LayeredWindow};
use crate::gfx::shapes::{fill_path, rounded_rect, stroke_path};
use crate::gfx::text::{draw_text, fit_ellipsis, measure, FontKind};
use crate::hooks;
use crate::theme::{self, Palette};
use crate::tracker::{self, AppGroup};
use std::cell::RefCell;
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetCursorPos, GetForegroundWindow, IsIconic, KillTimer, PostMessageW, SetTimer,
    ShowWindow, ShowWindowAsync, SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNA, WM_CLOSE, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_TIMER,
};

const TIMER_SHOW_PANEL: usize = 20;
const TIMER_SAFETY: usize = 21;
const TIMER_DEMO_HIDE: usize = 22;

struct SwitcherEntry {
    app: AppGroup,
    profile: Option<DockProfileResolution>,
    key: String,
    label: String,
}

fn build_entries(raw: Vec<(AppGroup, Option<DockProfileResolution>)>) -> Vec<SwitcherEntry> {
    let mut out: Vec<SwitcherEntry> = Vec::new();
    for (app, profile) in raw {
        if let Some(ref prof) = profile {
            if let Some(existing) = out.iter_mut().find(|e| {
                e.profile
                    .as_ref()
                    .is_some_and(|ep| ep.spec.matches(&prof.spec))
            }) {
                for hwnd in app.windows {
                    if !existing.app.windows.contains(&hwnd) {
                        existing.app.windows.push(hwnd);
                    }
                }
                continue;
            }
        }
        let show_prof = profile.as_ref().is_some_and(|p| p.show_profile_identity);
        let key = if show_prof {
            profile
                .as_ref()
                .unwrap()
                .spec
                .encode()
                .to_ascii_lowercase()
        } else {
            app.key.clone()
        };
        let label = if show_prof {
            profile.as_ref().unwrap().tooltip_label.clone()
        } else {
            app.name.clone()
        };
        out.push(SwitcherEntry {
            app,
            profile,
            key,
            label,
        });
    }
    out
}

fn snapshot_entries() -> Vec<SwitcherEntry> {
    let mut raw = Vec::new();
    for app in tracker::snapshot() {
        raw.extend(browser_profiles::resolve_running_group_profiles(&app));
    }
    build_entries(raw)
}

#[derive(Clone, Copy, Default)]
struct IconRow {
    x0: f32,
    pitch: f32,
    count: usize,
}

impl IconRow {
    /// Slot under `x`; each icon owns half the gap on either side.
    fn slot_at(&self, x: f32) -> Option<usize> {
        let slot = ((x - self.x0) / self.pitch).floor();
        (self.pitch > 0.0 && slot >= 0.0 && slot < self.count as f32).then_some(slot as usize)
    }
}

/// Scrolls the row only as far as needed to keep `selected` in view.
fn scroll_to(first: usize, selected: usize, max_show: usize, len: usize) -> usize {
    first
        .clamp((selected + 1).saturating_sub(max_show), selected)
        .min(len.saturating_sub(max_show))
}

struct SwitcherState {
    win: LayeredWindow,
    cfg: Config,
    palette: Palette,
    active: bool,
    visible: bool,
    apps: Vec<SwitcherEntry>,
    selected: usize,
    /// First icon in view when there are more apps than fit.
    first: usize,
    row: IconRow,
    /// Cursor position when the panel opened, so an app is not picked until the mouse moves.
    cursor_at_show: POINT,
    scale: f32,
    mon_left: i32,
    mon_top: i32,
    mon_w: i32,
    mon_h: i32,
}

thread_local! {
    static SWITCHER: RefCell<Option<SwitcherState>> = const { RefCell::new(None) };
}

pub fn init(cfg: &Config) -> Result<(), String> {
    let win = LayeredWindow::create(
        w!("SaplingSwitcher"),
        w!("Sapling Switcher"),
        false,
        Some(switcher_wndproc),
    )?;
    let (mon_left, mon_top, mon_w, mon_h, scale) = primary_monitor_info();
    let palette = theme::current_palette(&cfg.theme);
    SWITCHER.with(|s| {
        *s.borrow_mut() = Some(SwitcherState {
            win,
            cfg: cfg.clone(),
            palette,
            active: false,
            visible: false,
            apps: Vec::new(),
            selected: 0,
            first: 0,
            row: IconRow::default(),
            cursor_at_show: POINT::default(),
            scale,
            mon_left,
            mon_top,
            mon_w,
            mon_h,
        });
    });
    Ok(())
}

pub fn destroy() {
    SWITCHER.with(|s| {
        if let Some(st) = s.borrow_mut().take() {
            unsafe {
                let _ = KillTimer(st.win.hwnd, TIMER_SHOW_PANEL);
                let _ = KillTimer(st.win.hwnd, TIMER_SAFETY);
                let _ = KillTimer(st.win.hwnd, TIMER_DEMO_HIDE);
            }
        }
    });
}

pub fn next() {
    step(1);
}

pub fn prev() {
    step(-1);
}

fn step(delta: isize) {
    let timer_hwnd = SWITCHER.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return None;
        };
        let st = guard.as_mut()?;
        if !st.active {
            st.apps = snapshot_entries();
            if st.apps.is_empty() {
                hooks::clear_switcher_active();
                return None;
            }
            st.active = true;
            st.visible = false;
            st.first = 0;
            st.selected = if st.apps.len() > 1 {
                if delta >= 0 {
                    1
                } else {
                    st.apps.len() - 1
                }
            } else {
                0
            };
            return Some((st.win.hwnd, true));
        }

        if !st.apps.is_empty() {
            let len = st.apps.len() as isize;
            st.selected = ((st.selected as isize + delta).rem_euclid(len)) as usize;
            if st.visible {
                st.render_and_present();
            }
        }
        Some((st.win.hwnd, false))
    });

    if let Some((hwnd, first_press)) = timer_hwnd {
        if first_press {
            unsafe {
                let _ = SetTimer(hwnd, TIMER_SHOW_PANEL, 150, None);
                if !crate::is_demo_mode() {
                    let _ = SetTimer(hwnd, TIMER_SAFETY, 100, None);
                }
            }
        }
    }
}

pub fn commit() {
    let target = SWITCHER.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return None;
        };
        let st = guard.as_mut()?;
        if !st.active {
            return None;
        }
        st.active = false;
        let was_visible = st.visible;
        st.visible = false;
        let top_win = st
            .apps
            .get(st.selected)
            .and_then(|e| e.app.windows.first().copied());
        st.apps.clear();
        st.win.release_surface();
        Some((st.win.hwnd, was_visible, top_win))
    });

    hooks::clear_switcher_active();

    if let Some((hwnd, was_visible, top_win)) = target {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_SHOW_PANEL);
            let _ = KillTimer(hwnd, TIMER_SAFETY);
            if was_visible {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        if was_visible {
            crate::trim_working_set();
        }
        if !crate::is_demo_mode() {
            if let Some(win) = top_win {
                activate::activate(win);
            }
        }
    }
}

pub fn cancel() {
    let hwnd = SWITCHER.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return None;
        };
        let st = guard.as_mut()?;
        st.active = false;
        st.visible = false;
        st.apps.clear();
        st.win.release_surface();
        Some(st.win.hwnd)
    });
    hooks::clear_switcher_active();

    if let Some(h) = hwnd {
        unsafe {
            let _ = KillTimer(h, TIMER_SHOW_PANEL);
            let _ = KillTimer(h, TIMER_SAFETY);
            let _ = ShowWindow(h, SW_HIDE);
        }
        crate::trim_working_set();
    }
}

/// Minimizes the selected app and moves on to the next one.
pub fn hide_selected() {
    let windows = SWITCHER.with(|s| {
        let Ok(guard) = s.try_borrow() else {
            return Vec::new();
        };
        guard
            .as_ref()
            .filter(|st| st.active)
            .and_then(|st| st.apps.get(st.selected))
            .map(|e| e.app.windows.clone())
            .unwrap_or_default()
    });
    if windows.is_empty() {
        return;
    }
    for w in windows {
        unsafe {
            let _ = ShowWindowAsync(w, SW_SHOWMINNOACTIVE);
        }
    }
    let only_app = SWITCHER.with(|s| s.borrow().as_ref().is_some_and(|st| st.apps.len() < 2));
    if only_app {
        cancel();
    } else {
        next();
    }
}

fn select_at(client_x: f32) -> bool {
    SWITCHER.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return false;
        };
        let Some(st) = guard.as_mut().filter(|st| st.active && st.visible) else {
            return false;
        };
        let Some(idx) = st.row.slot_at(client_x).map(|i| st.first + i) else {
            return false;
        };
        if idx >= st.apps.len() {
            return false;
        }
        if idx != st.selected {
            st.selected = idx;
            st.render_and_present();
        }
        true
    })
}

pub fn quit_selected() {
    let windows_to_close = SWITCHER.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return Vec::new();
        };
        let Some(st) = guard.as_mut() else {
            return Vec::new();
        };
        if !st.active || st.apps.is_empty() {
            return Vec::new();
        }
        let entry = st.apps.remove(st.selected);
        if st.apps.is_empty() {
            st.active = false;
            st.visible = false;
            st.win.release_surface();
            unsafe {
                let _ = ShowWindow(st.win.hwnd, SW_HIDE);
            }
            hooks::clear_switcher_active();
        } else {
            if st.selected >= st.apps.len() {
                st.selected = st.apps.len() - 1;
            }
            if st.visible {
                st.render_and_present();
            }
        }
        entry.app.windows
    });

    for w in windows_to_close {
        unsafe {
            let _ = PostMessageW(w, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn on_theme_changed(cfg: &Config) {
    SWITCHER.with(|s| {
        if let Ok(mut guard) = s.try_borrow_mut() {
            if let Some(st) = guard.as_mut() {
                st.cfg = cfg.clone();
                st.palette = theme::current_palette(&cfg.theme);
                if st.visible {
                    st.render_and_present();
                }
            }
        }
    });
}

pub fn on_windows_changed() {
    SWITCHER.with(|s| {
        if let Ok(mut guard) = s.try_borrow_mut() {
            if let Some(st) = guard.as_mut() {
                if st.active && st.visible {
                    let selected_key = st.apps.get(st.selected).map(|a| a.key.clone());
                    let new_apps = snapshot_entries();
                    if new_apps.is_empty() {
                        st.active = false;
                        st.visible = false;
                        unsafe {
                            let _ = ShowWindow(st.win.hwnd, SW_HIDE);
                        }
                        hooks::clear_switcher_active();
                        return;
                    }
                    st.selected = selected_key
                        .and_then(|k| new_apps.iter().position(|a| a.key == k))
                        .unwrap_or(0)
                        .min(new_apps.len() - 1);
                    st.apps = new_apps;
                    st.render_and_present();
                }
            }
        }
    });
}

pub fn same_app_next() {
    let fg = unsafe { GetForegroundWindow() };
    let apps = snapshot_entries();
    for entry in apps {
        if entry.app.windows.contains(&fg) && entry.app.windows.len() > 1 {
            // Windows are in Z-order, so the rearmost was used longest ago. Taking the next one
            // instead would only ever swap the front two.
            let mut others = entry.app.windows.iter().rev().copied().filter(|&w| w != fg);
            let rearmost = others.clone().next();
            let open = others.find(|&w| unsafe { !IsIconic(w).as_bool() });
            if let Some(w) = open.or(rearmost) {
                activate::activate(w);
            }
            return;
        }
    }
}

/// Shows the switcher panel immediately in `--demo switcher` without activating any window.
pub fn show_demo() {
    let hwnd = SWITCHER.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return None;
        };
        let st = guard.as_mut()?;
        st.apps = snapshot_entries();
        if st.apps.is_empty() {
            return None;
        }
        st.active = true;
        st.visible = true;
        st.selected = if st.apps.len() > 1 { 1 } else { 0 };
        st.render_and_present();
        Some(st.win.hwnd)
    });
    if let Some(h) = hwnd {
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNA);
            let _ = SetTimer(h, TIMER_DEMO_HIDE, 3000, None);
        }
    }
}

impl SwitcherState {
    fn render_and_present(&mut self) {
        if self.apps.is_empty() {
            return;
        }
        let (ml, mt, mw, mh, scale) = primary_monitor_info();
        self.mon_left = ml;
        self.mon_top = mt;
        self.mon_w = mw;
        self.mon_h = mh;
        self.scale = scale;

        let max_show = self.apps.len().min(10);
        let pad_x = 22.0 * scale;
        let pad_top = 20.0 * scale;
        let pad_bot = 16.0 * scale;
        let label_h = 24.0 * scale;

        let max_panel_w = (mw as f32 - 80.0 * scale).max(200.0);
        let mut icon_sz = 64.0 * scale;
        let mut gap = 16.0 * scale;
        let needed_w = max_show as f32 * icon_sz + (max_show.saturating_sub(1) as f32) * gap + pad_x * 2.0;
        if needed_w > max_panel_w && max_show > 0 {
            let factor = (max_panel_w - pad_x * 2.0) / (needed_w - pad_x * 2.0);
            icon_sz *= factor;
            gap *= factor;
        }

        let win_w = (max_show as f32 * icon_sz + (max_show.saturating_sub(1) as f32) * gap + pad_x * 2.0)
            .ceil() as i32;
        let win_h = (pad_top + icon_sz + 14.0 * scale + label_h + pad_bot).ceil() as i32;

        let win_x = ml + (mw - win_w) / 2;
        let win_y = mt + (mh - win_h) / 2;

        let Some(mut pm) = Pixmap::new(win_w.max(1) as u32, win_h.max(1) as u32) else {
            return;
        };
        let wf = win_w as f32;
        let hf = win_h as f32;

        let (panel_bg, panel_border, hl_fill, hl_border) = if self.palette.is_dark {
            (
                Color::from_rgba8(28, 28, 32, 232),
                Color::from_rgba8(255, 255, 255, 38),
                Color::from_rgba8(255, 255, 255, 38),
                Color::from_rgba8(255, 255, 255, 64),
            )
        } else {
            (
                Color::from_rgba8(246, 247, 250, 240),
                Color::from_rgba8(0, 0, 0, 28),
                Color::from_rgba8(0, 0, 0, 20),
                Color::from_rgba8(0, 0, 0, 38),
            )
        };

        if let Some(bg) = rounded_rect(1.0, 1.0, wf - 2.0, hf - 2.0, 18.0 * scale) {
            fill_path(&mut pm, &bg, panel_bg);
            stroke_path(&mut pm, &bg, panel_border, 1.0 * scale);
        }

        // Window start index if more than max_show apps
        self.first = scroll_to(self.first, self.selected, max_show, self.apps.len());
        let start = self.first;
        self.row = IconRow {
            x0: pad_x - gap * 0.5,
            pitch: icon_sz + gap,
            count: max_show,
        };
        let end = (start + max_show).min(self.apps.len());

        let mut x = pad_x;
        let y = pad_top;
        for idx in start..end {
            let entry = &self.apps[idx];
            if idx == self.selected {
                let hl_pad = 7.0 * scale;
                if let Some(hl) = rounded_rect(
                    x - hl_pad,
                    y - hl_pad,
                    icon_sz + hl_pad * 2.0,
                    icon_sz + hl_pad * 2.0,
                    12.0 * scale,
                ) {
                    fill_path(&mut pm, &hl, hl_fill);
                    stroke_path(&mut pm, &hl, hl_border, 1.0 * scale);
                }
            }

            let icon_pm = if let Some(prof) =
                entry.profile.as_ref().filter(|p| p.show_profile_identity)
            {
                browser_profiles::get_badged_icon_rc(
                    &prof.spec.exe,
                    &prof.browser_name,
                    self.cfg.dock.custom_icon_for(&prof.spec.exe),
                    &prof.badge,
                )
            } else {
                let icon_path = if let Some(prof) = &entry.profile {
                    prof.spec.exe.clone()
                } else {
                    entry
                        .app
                        .aumid
                        .as_ref()
                        .map(|a| format!(r"shell:AppsFolder\{a}"))
                        .unwrap_or_else(|| entry.app.exe.clone())
                };
                icons::get_icon_with_fallback_rc(&icon_path, &entry.app.exe, &entry.label)
            };
            let sx = icon_sz / icon_pm.width() as f32;
            let sy = icon_sz / icon_pm.height() as f32;
            let paint = PixmapPaint {
                opacity: 1.0,
                blend_mode: tiny_skia::BlendMode::SourceOver,
                quality: FilterQuality::Bicubic,
            };
            pm.draw_pixmap(
                0,
                0,
                (*icon_pm).as_ref(),
                &paint,
                Transform::from_scale(sx, sy).post_translate(x, y),
                None,
            );
            x += icon_sz + gap;
        }

        if let Some(sel) = self.apps.get(self.selected) {
            let font_px = 13.0 * scale;
            let label = fit_ellipsis(&sel.label, font_px, FontKind::Bold, wf - 32.0 * scale);
            let (tw, _) = measure(&label, font_px, FontKind::Bold);
            draw_text(
                &mut pm,
                &label,
                (wf - tw) * 0.5,
                pad_top + icon_sz + 14.0 * scale,
                font_px,
                FontKind::Bold,
                self.palette.text,
            );
        }

        self.win.present(win_x, win_y, &pm);
    }
}

unsafe extern "system" fn switcher_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            match wparam.0 {
                TIMER_SHOW_PANEL => {
                    let _ = KillTimer(hwnd, TIMER_SHOW_PANEL);
                    let show = SWITCHER.with(|s| {
                        let Ok(mut guard) = s.try_borrow_mut() else {
                            return false;
                        };
                        let Some(st) = guard.as_mut() else {
                            return false;
                        };
                        if !st.active || st.apps.is_empty() {
                            return false;
                        }
                        st.visible = true;
                        let _ = GetCursorPos(&mut st.cursor_at_show);
                        st.render_and_present();
                        true
                    });
                    if show {
                        let _ = ShowWindow(hwnd, SW_SHOWNA);
                    }
                }
                TIMER_SAFETY => {
                    if !crate::is_demo_mode() {
                        let alt_pressed = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
                        if !alt_pressed {
                            commit();
                        }
                    }
                }
                TIMER_DEMO_HIDE => {
                    let _ = KillTimer(hwnd, TIMER_DEMO_HIDE);
                    cancel();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut pt = POINT::default();
            let moved = GetCursorPos(&mut pt).is_ok()
                && SWITCHER.with(|s| {
                    s.try_borrow()
                        .is_ok_and(|g| g.as_ref().is_some_and(|st| st.cursor_at_show != pt))
                });
            if moved {
                select_at((lparam.0 as i16) as f32);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if select_at((lparam.0 as i16) as f32) {
                commit();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser_profiles::{BrowserEngine, ProfileBadgeSpec, ProfileKind, ProfilePinSpec};

    #[test]
    fn icon_row_hit_test_and_scroll() {
        let row = IconRow { x0: 10.0, pitch: 80.0, count: 3 };
        assert_eq!(row.slot_at(9.0), None);
        assert_eq!(row.slot_at(10.0), Some(0));
        assert_eq!(row.slot_at(95.0), Some(1));
        assert_eq!(row.slot_at(250.0), None);
        assert_eq!(IconRow::default().slot_at(5.0), None);

        assert_eq!(scroll_to(0, 3, 10, 4), 0);
        assert_eq!(scroll_to(0, 11, 10, 15), 2);
        // Picking an icon that is already in view must not scroll the row under the mouse
        assert_eq!(scroll_to(2, 5, 10, 15), 2);
        assert_eq!(scroll_to(5, 1, 10, 15), 1);
        // Apps closed since: do not leave empty slots at the end
        assert_eq!(scroll_to(5, 6, 10, 11), 1);
    }

    #[test]
    fn build_entries_merges_profiles_and_sets_profile_labels() {
        let exe = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        let make_app = |key: &str, raw_hwnds: &[isize]| AppGroup {
            key: key.into(),
            aumid: Some(key.into()),
            exe: exe.into(),
            name: "Google Chrome".into(),
            windows: raw_hwnds
                .iter()
                .map(|&h| HWND(h as *mut core::ffi::c_void))
                .collect(),
            relaunch_command: None,
            relaunch_display_name: None,
            relaunch_icon: None,
        };
        let make_prof = |id: &str, name: &str, show: bool| DockProfileResolution {
            spec: ProfilePinSpec {
                engine: BrowserEngine::Chromium,
                exe: exe.into(),
                profile_id: id.into(),
                user_data_dir: None,
                kind: ProfileKind::Regular,
            },
            browser_name: "Google Chrome".into(),
            profile_name: name.into(),
            show_profile_identity: show,
            badge: ProfileBadgeSpec {
                kind: ProfileKind::Regular,
                display_name: name.into(),
                avatar_path: None,
                avatar_mtime: 0,
                color_rgba: [10, 132, 255, 255],
            },
            tooltip_label: format!("Google Chrome — {name}"),
        };

        let entries = build_entries(vec![
            (
                make_app("chrome.default", &[1, 2]),
                Some(make_prof("Default", "ChrisZo", true)),
            ),
            (
                make_app("chrome.exe", &[2, 3]),
                Some(make_prof("Default", "ChrisZo", true)),
            ),
            (
                make_app("chrome.profile1", &[4]),
                Some(make_prof("Profile 1", "Work", true)),
            ),
            (make_app("chrome.picker", &[5]), None),
        ]);

        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "Google Chrome — ChrisZo");
        let raw0: Vec<isize> = entries[0].app.windows.iter().map(|h| h.0 as isize).collect();
        assert_eq!(raw0, vec![1, 2, 3]);
        assert_eq!(entries[1].label, "Google Chrome — Work");
        assert_ne!(entries[0].key, entries[1].key);
        assert_eq!(entries[2].label, "Google Chrome");
    }
}
