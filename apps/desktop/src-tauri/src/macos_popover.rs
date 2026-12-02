use std::ffi::{CString, c_char, c_void};

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct NSPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct NSSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct NSRect {
    pub origin: NSPoint,
    pub size: NSSize,
}

// NSWindowCollectionBehavior:
// CanJoinAllSpaces (1<<0) | Stationary (1<<4) | IgnoresCycle (1<<6) | FullScreenAuxiliary (1<<8)
const POPOVER_COLLECTION_BEHAVIOR: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
// NSPopUpMenuWindowLevel (101): floats cleanly above native Full-Screen Spaces
const NS_POPUP_MENU_WINDOW_LEVEL: isize = 101;
const MENU_BAR_GAP_PT: f64 = 10.0;
const SCREEN_EDGE_MARGIN_PT: f64 = 12.0;

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

fn class(name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap();
    unsafe { objc_getClass(c.as_ptr()) }
}

fn sel(name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap();
    unsafe { sel_registerName(c.as_ptr()) }
}

unsafe fn send_void(obj: *mut c_void, s: *mut c_void) {
    let f: extern "C" fn(*mut c_void, *mut c_void) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s);
}

unsafe fn send_ptr(obj: *mut c_void, s: *mut c_void, arg: *mut c_void) {
    let f: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s, arg);
}

unsafe fn send_obj(obj: *mut c_void, s: *mut c_void) -> *mut c_void {
    let f: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s)
}

unsafe fn send_obj_at(obj: *mut c_void, s: *mut c_void, idx: usize) -> *mut c_void {
    let f: extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s, idx)
}

unsafe fn send_usize(obj: *mut c_void, s: *mut c_void) -> usize {
    let f: extern "C" fn(*mut c_void, *mut c_void) -> usize =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s)
}

unsafe fn send_f64(obj: *mut c_void, s: *mut c_void) -> f64 {
    let f: extern "C" fn(*mut c_void, *mut c_void) -> f64 =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s)
}

unsafe fn send_set_usize(obj: *mut c_void, s: *mut c_void, val: usize) {
    let f: extern "C" fn(*mut c_void, *mut c_void, usize) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s, val);
}

unsafe fn send_set_isize(obj: *mut c_void, s: *mut c_void, val: isize) {
    let f: extern "C" fn(*mut c_void, *mut c_void, isize) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s, val);
}

unsafe fn send_set_bool(obj: *mut c_void, s: *mut c_void, val: bool) {
    let f: extern "C" fn(*mut c_void, *mut c_void, bool) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s, val);
}

unsafe fn send_set_point(obj: *mut c_void, s: *mut c_void, pt: NSPoint) {
    let f: extern "C" fn(*mut c_void, *mut c_void, NSPoint) =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s, pt);
}

unsafe fn send_point(obj: *mut c_void, s: *mut c_void) -> NSPoint {
    let f: extern "C" fn(*mut c_void, *mut c_void) -> NSPoint =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s)
}

#[cfg(target_arch = "aarch64")]
unsafe fn send_rect(obj: *mut c_void, s: *mut c_void) -> NSRect {
    let f: extern "C" fn(*mut c_void, *mut c_void) -> NSRect =
        unsafe { std::mem::transmute(objc_msgSend as *const ()) };
    f(obj, s)
}

#[cfg(target_arch = "x86_64")]
unsafe fn send_rect(obj: *mut c_void, s: *mut c_void) -> NSRect {
    let f: extern "C" fn(*mut NSRect, *mut c_void, *mut c_void) =
        unsafe { std::mem::transmute(objc_msgSend_stret as *const ()) };
    let mut out = NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize { width: 0.0, height: 0.0 },
    };
    f(&mut out, obj, s);
    out
}

pub fn point_in_rect(pt: NSPoint, r: NSRect) -> bool {
    pt.x >= r.origin.x
        && pt.x <= r.origin.x + r.size.width
        && pt.y >= r.origin.y
        && pt.y <= r.origin.y + r.size.height
}

pub fn mouse_location() -> NSPoint {
    let cls = class("NSEvent");
    unsafe { send_point(cls, sel("mouseLocation")) }
}

pub fn pressed_mouse_buttons() -> usize {
    let cls = class("NSEvent");
    unsafe { send_usize(cls, sel("pressedMouseButtons")) }
}

pub fn window_frame(ns_window: *mut c_void) -> NSRect {
    if ns_window.is_null() {
        return NSRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size: NSSize { width: 0.0, height: 0.0 },
        };
    }
    unsafe { send_rect(ns_window, sel("frame")) }
}

pub fn configure_popover_window(ns_window: *mut c_void) {
    if ns_window.is_null() {
        return;
    }
    unsafe {
        send_set_usize(
            ns_window,
            sel("setCollectionBehavior:"),
            POPOVER_COLLECTION_BEHAVIOR,
        );
        send_set_isize(ns_window, sel("setLevel:"), NS_POPUP_MENU_WINDOW_LEVEL);
        send_set_bool(ns_window, sel("setHidesOnDeactivate:"), false);
        send_set_bool(ns_window, sel("setHasShadow:"), true);
    }
}

pub fn hide_popover(ns_window: *mut c_void) {
    if ns_window.is_null() {
        return;
    }
    unsafe {
        send_ptr(ns_window, sel("orderOut:"), std::ptr::null_mut());
    }
}

fn find_screen_for_point(pt: NSPoint) -> *mut c_void {
    let screen_cls = class("NSScreen");
    let screens = unsafe { send_obj(screen_cls, sel("screens")) };
    if !screens.is_null() {
        let count = unsafe { send_usize(screens, sel("count")) };
        let sel_obj_at = sel("objectAtIndex:");
        let sel_frame = sel("frame");
        for i in 0..count {
            let scr = unsafe { send_obj_at(screens, sel_obj_at, i) };
            if !scr.is_null() {
                let frame = unsafe { send_rect(scr, sel_frame) };
                if point_in_rect(pt, frame) {
                    return scr;
                }
            }
        }
    }
    unsafe { send_obj(screen_cls, sel("mainScreen")) }
}

pub fn present_popover(ns_window: *mut c_void, from_tray: bool) -> NSPoint {
    let mouse = mouse_location();
    if ns_window.is_null() {
        return mouse;
    }

    configure_popover_window(ns_window);

    let screen = find_screen_for_point(mouse);
    if !screen.is_null() {
        let sf = unsafe { send_rect(screen, sel("frame")) };
        let vf = unsafe { send_rect(screen, sel("visibleFrame")) };
        let scale = unsafe { send_f64(screen, sel("backingScaleFactor")) };
        let wf = window_frame(ns_window);
        let win_w = wf.size.width.max(392.0);

        let sf_top = sf.origin.y + sf.size.height;
        let vf_top = vf.origin.y + vf.size.height;
        let visible_menubar_h = sf_top - vf_top;

        let menubar_bottom = if visible_menubar_h >= 20.0 {
            vf_top
        } else {
            let reserve = if scale >= 2.0 { 38.0 } else { 28.0 };
            sf_top - reserve
        };

        let top_y = menubar_bottom - MENU_BAR_GAP_PT;

        let raw_x = if from_tray {
            mouse.x - (win_w / 2.0)
        } else {
            vf.origin.x + vf.size.width - win_w - SCREEN_EDGE_MARGIN_PT
        };

        let min_x = vf.origin.x + SCREEN_EDGE_MARGIN_PT;
        let max_x = (vf.origin.x + vf.size.width - win_w - SCREEN_EDGE_MARGIN_PT).max(min_x);
        let clamped_x = raw_x.clamp(min_x, max_x);

        unsafe {
            send_set_point(
                ns_window,
                sel("setFrameTopLeftPoint:"),
                NSPoint { x: clamped_x, y: top_y },
            );
        }
    }

    // Present strictly with orderFrontRegardless (never win.show() / makeKeyAndOrderFront)
    // so macOS displays it directly inside the active Full-Screen Space.
    unsafe {
        send_void(ns_window, sel("orderFrontRegardless"));
    }

    mouse
}