//! The window without Windows' title bar: the tabs are in its place, with the
//! window's three buttons beside them. Windows still has the frame around it,
//! and with it the shadow, moving, resizing, snapping and the list of layouts
//! over the maximize button; it only has to be told what is where. The three
//! buttons are drawn by the shell and act here.

use iced::Rectangle;
use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetUpdateRect, ScreenToClient};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_LBUTTON};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Parts of the window that Windows takes care of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// Empty room beside the tabs: moves the window.
    Beside,
    /// The logo: moves the window too.
    Logo,
    Minimize,
    Maximize,
    Close,
}

/// How many `Part`s there are.
const ALL: usize = 5;

thread_local! {
    /// All our windows. Windows asks on the thread that draws.
    static KNOWN: RefCell<HashMap<isize, Known>> = RefCell::default();
    /// The mouse is on one of the three buttons, which for Windows are not in the window.
    static ON_BUTTON: Cell<bool> = const { Cell::new(false) };
    /// The button that the mouse went down on.
    static PRESSED: Cell<Option<u32>> = const { Cell::new(None) };
}

/// What is known about one window.
#[derive(Clone, Copy, Default)]
struct Known {
    /// Where the parts were drawn last.
    parts: [Rectangle; ALL],
    /// Something is open that a click anywhere closes, so the shell needs the clicks.
    covered: bool,
}

fn know(hwnd: isize, change: impl FnOnce(&mut Known)) {
    KNOWN.with_borrow_mut(|all| change(all.entry(hwnd).or_default()));
}

pub fn set_part(hwnd: isize, part: Part, bounds: Rectangle) {
    know(hwnd, |k| k.parts[part as usize] = bounds);
}

pub fn set_covered(hwnd: isize, covered: bool) {
    know(hwnd, |k| k.covered = covered);
}

/// The window is gone.
pub fn forget(hwnd: isize) {
    KNOWN.with_borrow_mut(|all| all.remove(&hwnd));
}

/// A window that was moved and let go, and where the mouse is said to be, in tests.
type LetGo = (isize, Option<(i32, i32)>);

static LET_GO: Mutex<Option<UnboundedSender<LetGo>>> = Mutex::new(None);

/// Tells of every window that the user has moved, once it is let go.
pub fn let_go() -> UnboundedReceiver<LetGo> {
    let (tell, told) = unbounded();
    if let Ok(mut to) = LET_GO.lock() {
        *to = Some(tell);
    }
    told
}

/// Takes the title bar away. To be called on the window's own thread.
pub fn install(hwnd: isize) {
    let hwnd = hwnd as HWND;
    // SAFETY: our own window, on its own thread; `frame` lives as long as the program.
    unsafe {
        SetWindowSubclass(hwnd, Some(frame), 2, 0);
        let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, same | SWP_FRAMECHANGED);
    }
}

pub fn is_maximized(hwnd: isize) -> bool {
    // SAFETY: a question about our own window.
    unsafe { IsZoomed(hwnd as HWND) != 0 }
}

/// What a point inside the window is to Windows. `edge` is how much of the top
/// resizes the window, in the same logical pixels as all else.
fn hit(x: f32, y: f32, width: f32, edge: f32, parts: &[Rectangle; ALL], covered: bool) -> u32 {
    let at = iced::Point::new(x, y);
    if y < edge {
        // Corners reach further along the edge, as everywhere in Windows.
        return match () {
            _ if x < 2.0 * edge => HTTOPLEFT,
            _ if x >= width - 2.0 * edge => HTTOPRIGHT,
            _ => HTTOP,
        };
    }
    let [beside, logo, minimize, maximize, close] = parts;
    match () {
        _ if minimize.contains(at) => HTMINBUTTON,
        _ if maximize.contains(at) => HTMAXBUTTON,
        _ if close.contains(at) => HTCLOSE,
        _ if !covered && (beside.contains(at) || logo.contains(at)) => HTCAPTION,
        _ => HTCLIENT,
    }
}

/// The three buttons act here and not in the shell: whatever is open or busy
/// there, they work, as they do in every other window.
fn press(h: HWND, button: u32) {
    // SAFETY: messages to our own window, the ones Windows' own buttons send.
    unsafe {
        let (msg, w) = match button {
            HTMINBUTTON => (WM_SYSCOMMAND, SC_MINIMIZE),
            HTMAXBUTTON if IsZoomed(h) != 0 => (WM_SYSCOMMAND, SC_RESTORE),
            HTMAXBUTTON => (WM_SYSCOMMAND, SC_MAXIMIZE),
            _ => (WM_CLOSE, 0),
        };
        PostMessageW(h, msg, w as WPARAM, 0);
    }
}

fn point(l: LPARAM) -> POINT {
    POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 }
}

fn pack(p: POINT) -> LPARAM {
    ((p.y & 0xFFFF) << 16 | (p.x & 0xFFFF)) as LPARAM
}

unsafe extern "system" fn frame(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    // SAFETY: Windows calls this with its own arguments; only Win32 calls on the
    // same window follow, and the pointer of WM_NCCALCSIZE is valid by contract.
    unsafe {
        let pass = |msg, w, l| DefSubclassProc(h, msg, w, l);
        // In full screen there is no frame to take care of.
        let framed = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME != 0;
        if !framed {
            return pass(msg, w, l);
        }
        let dpi = GetDpiForWindow(h).max(96);
        let scale = dpi as f32 / 96.0;
        let to_client = |l| {
            let mut p = point(l);
            ScreenToClient(h, &mut p);
            p
        };
        let button = Some(w as u32).filter(|b| [HTMINBUTTON, HTMAXBUTTON, HTCLOSE].contains(b));
        match msg {
            WM_NCCALCSIZE if w != 0 => {
                let area = l as *mut RECT;
                let top = (*area).top;
                let result = pass(msg, w, l);
                if result == 0 {
                    // A maximized window reaches beyond the screen by its frame.
                    let beyond = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    (*area).top = top + if IsZoomed(h) != 0 { beyond } else { 0 };
                }
                result
            }
            WM_PAINT => {
                // Without an area it is only the shell that wants another frame.
                if GetUpdateRect(h, std::ptr::null_mut(), 0) != 0 {
                    iced_tiny_skia::window::compositor::expose(h as isize);
                }
                pass(msg, w, l)
            }
            WM_NCHITTEST => {
                let known = pass(msg, w, l);
                if known != HTCLIENT as LRESULT {
                    return known;
                }
                let p = to_client(l);
                let mut inside = RECT::default();
                GetClientRect(h, &mut inside);
                let edge = if IsZoomed(h) != 0 { 0.0 } else { 5.0 };
                let (x, y, width) = (p.x as f32 / scale, p.y as f32 / scale, inside.right as f32 / scale);
                let known = KNOWN.with_borrow(|all| all.get(&(h as isize)).copied()).unwrap_or_default();
                hit(x, y, width, edge, &known.parts, known.covered) as LRESULT
            }
            WM_EXITSIZEMOVE => {
                let test = l != 0 && aero_engine::NEVER_FOCUS.load(std::sync::atomic::Ordering::Relaxed);
                let at = test.then(|| point(l)).map(|p| (p.x, p.y));
                if let Some(tell) = LET_GO.lock().ok().as_ref().and_then(|t| t.as_ref()) {
                    let _ = tell.unbounded_send((h as isize, at));
                }
                pass(msg, w, l)
            }
            // The shell draws the buttons, so it still hears of the mouse on them.
            WM_NCMOUSEMOVE if button.is_some() => {
                ON_BUTTON.set(true);
                // Let go somewhere else in the meantime.
                if GetKeyState(VK_LBUTTON as i32) >= 0 {
                    PRESSED.set(None);
                }
                pass(WM_MOUSEMOVE, 0, pack(to_client(l)));
                let mut until = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut until);
                // Windows shows its list of layouts over the maximize button.
                if button == Some(HTMAXBUTTON) { pass(msg, w, l) } else { 0 }
            }
            WM_NCMOUSEMOVE | WM_NCMOUSELEAVE if ON_BUTTON.replace(false) => {
                pass(WM_MOUSELEAVE, 0, 0);
                pass(msg, w, l)
            }
            WM_MOUSELEAVE if ON_BUTTON.get() => 0,
            // Passed on, Windows would wait here for the mouse to come up and draw
            // the buttons of old.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button.is_some() => {
                PRESSED.set(button);
                0
            }
            WM_NCLBUTTONUP if button.is_some() => {
                if PRESSED.take() == button {
                    press(h, w as u32);
                }
                0
            }
            // Maximized, the tabs begin a little below the edge of the screen;
            // a click right at the edge still means the tab under it.
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
                if IsZoomed(h) != 0 =>
            {
                let mut p = point(l);
                let tabs = ((crate::theme::STRIP_PAD + 1.0) * scale) as i32;
                if (0..tabs).contains(&p.y) {
                    p.y = tabs;
                }
                pass(msg, w, pack(p))
            }
            _ => pass(msg, w, l),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_of_the_window_acts_like_a_title_bar() {
        let part = |x, width| Rectangle { x, y: 0.0, width, height: 46.0 };
        let parts = [part(400.0, 300.0), part(0.0, 40.0), part(804.0, 46.0), part(850.0, 46.0), part(896.0, 46.0)];
        let hit = |x, y, edge, covered| super::hit(x, y, 1000.0, edge, &parts, covered);
        assert_eq!((hit(500.0, 20.0, 5.0, false), hit(20.0, 20.0, 5.0, false)), (HTCAPTION, HTCAPTION));
        assert_eq!((hit(200.0, 20.0, 5.0, false), hit(500.0, 60.0, 5.0, false)), (HTCLIENT, HTCLIENT), "a tab, the toolbar");
        // Also while a menu is open.
        assert_eq!([810.0, 860.0, 900.0].map(|x| hit(x, 20.0, 5.0, true)), [HTMINBUTTON, HTMAXBUTTON, HTCLOSE]);
        assert_eq!(hit(500.0, 20.0, 5.0, true), HTCLIENT, "the click closes what is open");
        assert_eq!((hit(500.0, 2.0, 5.0, false), hit(3.0, 2.0, 5.0, false), hit(998.0, 2.0, 5.0, false)), (HTTOP, HTTOPLEFT, HTTOPRIGHT));
        assert_eq!(hit(500.0, 0.0, 0.0, false), HTCAPTION, "maximized: no edge to pull");
    }

    #[test]
    fn points_left_of_and_above_the_screen_survive() {
        let p = point(pack(POINT { x: -595, y: -2160 }));
        assert_eq!((p.x, p.y), (-595, -2160));
    }
}
