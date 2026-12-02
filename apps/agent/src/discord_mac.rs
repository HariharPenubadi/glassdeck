use std::{
    ffi::{CStr, CString, c_char, c_void},
    process::Command,
    sync::atomic::{AtomicI32, Ordering},
    thread,
    time::Duration,
};

type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFNumberRef = *const c_void;
type CFBooleanRef = *const c_void;
type AXUIElementRef = *const c_void;
type CFIndex = isize;
type AXError = i32;

const K_AX_ERROR_SUCCESS: AXError = 0;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: isize = 3;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: CFBooleanRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFStringCreateWithCString(
        alloc: CFTypeRef,
        c_str: *const c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: CFIndex,
        encoding: u32,
    ) -> u8;
    fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
    fn CFNumberGetValue(number: CFNumberRef, the_type: isize, value_ptr: *mut c_void) -> u8;
    fn CFBooleanGetValue(boolean: CFBooleanRef) -> u8;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> AXError;
    fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> AXError;
}

struct CfOwned(CFTypeRef);

impl CfOwned {
    fn new(ptr: CFTypeRef) -> Option<Self> {
        if ptr.is_null() { None } else { Some(Self(ptr)) }
    }

    fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn make_cf_string(s: &str) -> Option<CfOwned> {
    let c = CString::new(s).ok()?;
    let ptr = unsafe {
        CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), K_CF_STRING_ENCODING_UTF8)
    };
    CfOwned::new(ptr)
}

fn cf_to_string(ptr: CFTypeRef) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        if CFGetTypeID(ptr) != CFStringGetTypeID() {
            return None;
        }
        let mut buf = [0 as c_char; 512];
        if CFStringGetCString(
            ptr,
            buf.as_mut_ptr(),
            buf.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
        ) == 0
        {
            return None;
        }
        Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }
}

fn cf_to_bool(ptr: CFTypeRef) -> Option<bool> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        let tid = CFGetTypeID(ptr);
        if tid == CFNumberGetTypeID() {
            let mut val: i32 = 0;
            if CFNumberGetValue(ptr, K_CF_NUMBER_SINT32_TYPE, &mut val as *mut i32 as *mut c_void)
                != 0
            {
                return Some(val != 0);
            }
        } else if tid == CFBooleanGetTypeID() {
            return Some(CFBooleanGetValue(ptr) != 0);
        } else if tid == CFStringGetTypeID() {
            if let Some(s) = cf_to_string(ptr) {
                if s == "1" || s.eq_ignore_ascii_case("true") {
                    return Some(true);
                }
                if s == "0" || s.eq_ignore_ascii_case("false") {
                    return Some(false);
                }
            }
        }
    }
    None
}

fn copy_attr(el: AXUIElementRef, key: CFStringRef) -> Option<CfOwned> {
    let mut out: CFTypeRef = std::ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(el, key, &mut out) };
    if err == K_AX_ERROR_SUCCESS {
        CfOwned::new(out)
    } else {
        None
    }
}

struct AxKeys {
    windows: CfOwned,
    children: CfOwned,
    role: CfOwned,
    desc: CfOwned,
    value: CfOwned,
    manual_ax: CfOwned,
    press: CfOwned,
}

impl AxKeys {
    fn new() -> Option<Self> {
        Some(Self {
            windows: make_cf_string("AXWindows")?,
            children: make_cf_string("AXChildren")?,
            role: make_cf_string("AXRole")?,
            desc: make_cf_string("AXDescription")?,
            value: make_cf_string("AXValue")?,
            manual_ax: make_cf_string("AXManualAccessibility")?,
            press: make_cf_string("AXPress")?,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscordMacState {
    pub running: bool,
    pub in_voice: bool,
    pub muted: bool,
    pub deafened: bool,
    pub synced: bool,
}

static CACHED_PID: AtomicI32 = AtomicI32::new(0);
static AX_ENABLED_PID: AtomicI32 = AtomicI32::new(0);

pub fn is_accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

fn lookup_discord_pid() -> Option<i32> {
    let out = Command::new("pgrep").args(["-x", "Discord"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Ok(pid) = line.trim().parse::<i32>() {
            if pid > 0 {
                return Some(pid);
            }
        }
    }
    None
}

fn get_discord_app(keys: &AxKeys) -> Option<(i32, CfOwned)> {
    let cached = CACHED_PID.load(Ordering::Relaxed);
    if cached > 0 {
        if let Some(app) = CfOwned::new(unsafe { AXUIElementCreateApplication(cached) }) {
            if copy_attr(app.as_ptr(), keys.role.as_ptr()).is_some() {
                return Some((cached, app));
            }
        }
        CACHED_PID.store(0, Ordering::Relaxed);
    }

    let pid = lookup_discord_pid()?;
    CACHED_PID.store(pid, Ordering::Relaxed);
    let app = CfOwned::new(unsafe { AXUIElementCreateApplication(pid) })?;
    Some((pid, app))
}

fn ensure_manual_accessibility(pid: i32, ax_app: AXUIElementRef, keys: &AxKeys) {
    if AX_ENABLED_PID.load(Ordering::Relaxed) != pid {
        unsafe {
            AXUIElementSetAttributeValue(ax_app, keys.manual_ax.as_ptr(), kCFBooleanTrue);
        }
        AX_ENABLED_PID.store(pid, Ordering::Relaxed);
        thread::sleep(Duration::from_millis(140));
    }
}

struct WalkResult {
    found_controls: bool,
    in_voice: bool,
    muted: bool,
    deafened: bool,
    pressed: bool,
}

fn walk_tree(
    el: AXUIElementRef,
    keys: &AxKeys,
    press_target: Option<&str>,
    depth: usize,
    visited: &mut usize,
    res: &mut WalkResult,
) {
    if depth > 45 || *visited > 20_000 {
        return;
    }
    if press_target.is_some() && res.pressed {
        return;
    }
    *visited += 1;

    let role = copy_attr(el, keys.role.as_ptr()).and_then(|v| cf_to_string(v.as_ptr()));
    if let Some(ref r) = role {
        if r == "AXCheckBox" || r == "AXButton" {
            if let Some(desc) =
                copy_attr(el, keys.desc.as_ptr()).and_then(|v| cf_to_string(v.as_ptr()))
            {
                if r == "AXCheckBox" && desc == "Mute" {
                    res.found_controls = true;
                    if let Some(val) =
                        copy_attr(el, keys.value.as_ptr()).and_then(|v| cf_to_bool(v.as_ptr()))
                    {
                        res.muted = val;
                    }
                    if press_target == Some("Mute") {
                        let err = unsafe { AXUIElementPerformAction(el, keys.press.as_ptr()) };
                        res.pressed = err == K_AX_ERROR_SUCCESS;
                        return;
                    }
                } else if r == "AXCheckBox" && desc == "Deafen" {
                    res.found_controls = true;
                    if let Some(val) =
                        copy_attr(el, keys.value.as_ptr()).and_then(|v| cf_to_bool(v.as_ptr()))
                    {
                        res.deafened = val;
                    }
                    if press_target == Some("Deafen") {
                        let err = unsafe { AXUIElementPerformAction(el, keys.press.as_ptr()) };
                        res.pressed = err == K_AX_ERROR_SUCCESS;
                        return;
                    }
                } else if r == "AXButton" && desc == "Disconnect" {
                    res.found_controls = true;
                    res.in_voice = true;
                    if press_target == Some("Disconnect") {
                        let err = unsafe { AXUIElementPerformAction(el, keys.press.as_ptr()) };
                        res.pressed = err == K_AX_ERROR_SUCCESS;
                        return;
                    }
                } else if r == "AXButton"
                    && press_target == Some("Camera")
                    && (desc == "Turn On Camera" || desc == "Turn Off Camera")
                {
                    let err = unsafe { AXUIElementPerformAction(el, keys.press.as_ptr()) };
                    res.pressed = err == K_AX_ERROR_SUCCESS;
                    return;
                }
            }
        }
    }

    let Some(children) = copy_attr(el, keys.children.as_ptr()) else {
        return;
    };
    unsafe {
        if CFGetTypeID(children.as_ptr()) != CFArrayGetTypeID() {
            return;
        }
        let count = CFArrayGetCount(children.as_ptr());
        for i in 0..count {
            if press_target.is_some() && res.pressed {
                break;
            }
            let child = CFArrayGetValueAtIndex(children.as_ptr(), i);
            if !child.is_null() {
                walk_tree(child, keys, press_target, depth + 1, visited, res);
            }
        }
    }
}

fn scan_windows(ax_app: AXUIElementRef, keys: &AxKeys, press_target: Option<&str>) -> WalkResult {
    let mut res = WalkResult {
        found_controls: false,
        in_voice: false,
        muted: false,
        deafened: false,
        pressed: false,
    };

    let Some(wins) = copy_attr(ax_app, keys.windows.as_ptr()) else {
        return res;
    };

    unsafe {
        if CFGetTypeID(wins.as_ptr()) != CFArrayGetTypeID() {
            return res;
        }
        let count = CFArrayGetCount(wins.as_ptr());
        let mut visited = 0usize;
        for i in 0..count {
            let win = CFArrayGetValueAtIndex(wins.as_ptr(), i);
            if !win.is_null() {
                walk_tree(win, keys, press_target, 0, &mut visited, &mut res);
            }
            if press_target.is_some() && res.pressed {
                break;
            }
        }
    }

    res
}

pub fn read_state() -> DiscordMacState {
    if !is_accessibility_trusted() {
        return DiscordMacState::default();
    }
    let Some(keys) = AxKeys::new() else {
        return DiscordMacState::default();
    };
    let Some((pid, ax_app)) = get_discord_app(&keys) else {
        return DiscordMacState::default();
    };

    ensure_manual_accessibility(pid, ax_app.as_ptr(), &keys);
    let res = scan_windows(ax_app.as_ptr(), &keys, None);

    DiscordMacState {
        running: true,
        in_voice: res.in_voice,
        muted: res.muted,
        deafened: res.deafened,
        synced: res.found_controls,
    }
}

/// Directly clicks Mute / Deafen / Disconnect / Camera inside Discord via AXPress.
/// Returns `Some(updated_state)` if handled via native Accessibility, or `None` to fallback.
pub fn perform_action(action_id: &str) -> Option<DiscordMacState> {
    let target = match action_id {
        "discord.mute" => "Mute",
        "discord.deafen" => "Deafen",
        "discord.disconnect" => "Disconnect",
        "discord.video" => "Camera",
        _ => return None,
    };

    if !is_accessibility_trusted() {
        return None;
    }
    let keys = AxKeys::new()?;
    let (pid, ax_app) = get_discord_app(&keys)?;
    ensure_manual_accessibility(pid, ax_app.as_ptr(), &keys);

    let mut res = scan_windows(ax_app.as_ptr(), &keys, Some(target));

    // If Discord was hidden/minimized on another Space, surface once and retry AXPress
    if !res.pressed && !res.found_controls {
        let _ = Command::new("open").args(["-a", "Discord"]).output();
        thread::sleep(Duration::from_millis(240));
        unsafe {
            AXUIElementSetAttributeValue(
                ax_app.as_ptr(),
                keys.manual_ax.as_ptr(),
                kCFBooleanTrue,
            );
        }
        thread::sleep(Duration::from_millis(120));
        res = scan_windows(ax_app.as_ptr(), &keys, Some(target));
    }

    if !res.pressed {
        return None;
    }

    // Wait briefly for Discord's React UI state to flip, then read ground truth
    thread::sleep(Duration::from_millis(110));
    Some(read_state())
}