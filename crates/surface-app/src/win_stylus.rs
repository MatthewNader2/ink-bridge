//! Native Windows 10 WM_POINTER stylus hook for MPP 2.0 pens (Metapen M3 Pro / Surface Pen).
//! Compiles to a zero-cost stub on Linux/macOS.

#[cfg(windows)]
mod imp {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::Pointer::{
        GetPointerPenInfo, GetPointerType, POINTER_PEN_INFO,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, PT_PEN, WM_POINTERDOWN, WM_POINTERENTER, WM_POINTERLEAVE,
        WM_POINTERUP, WM_POINTERUPDATE,
    };

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> HWND;
        fn UnregisterTouchWindow(hwnd: HWND) -> i32;
    }

    const PEN_FLAG_BARREL: u32 = 0x0000_0001;
    const PEN_FLAG_INVERTED: u32 = 0x0000_0002;
    const PEN_FLAG_ERASER: u32 = 0x0000_0004;

    static HOOKED: AtomicBool = AtomicBool::new(false);
    static PRESSURE_BITS: AtomicU32 = AtomicU32::new(0.65_f32.to_bits());
    static PEN_FLAGS: AtomicU32 = AtomicU32::new(0);
    static LAST_PEN_MS: AtomicU64 = AtomicU64::new(0);
    static LAST_PEN_POINTER_ID: AtomicU64 = AtomicU64::new(0);
    static EPOCH: OnceLock<Instant> = OnceLock::new();

    fn now_ms() -> u64 {
        EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _uid: usize,
        _ref_data: usize,
    ) -> LRESULT {
        if matches!(
            msg,
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERENTER | WM_POINTERLEAVE
        ) {
            let pointer_id = (wparam & 0xFFFF) as u32;
            let mut ptype: i32 = 0;
            if unsafe { GetPointerType(pointer_id, &mut ptype) } != 0 && ptype == PT_PEN {
                LAST_PEN_MS.store(now_ms(), Ordering::Relaxed);
                LAST_PEN_POINTER_ID.store(pointer_id as u64, Ordering::Relaxed);
                let mut pen_info: POINTER_PEN_INFO = unsafe { std::mem::zeroed() };
                if unsafe { GetPointerPenInfo(pointer_id, &mut pen_info) } != 0 {
                    let p = if pen_info.pressure == 0 {
                        0.55_f32
                    } else {
                        (pen_info.pressure as f32 / 1024.0).clamp(0.05, 1.0)
                    };
                    PRESSURE_BITS.store(p.to_bits(), Ordering::Relaxed);
                    PEN_FLAGS.store(pen_info.penFlags, Ordering::Relaxed);
                }
                if msg == WM_POINTERUP || msg == WM_POINTERLEAVE {
                    PEN_FLAGS.store(0, Ordering::Relaxed);
                }
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    pub fn install_hook_once() {
        if HOOKED.load(Ordering::Relaxed) {
            return;
        }
        let mut hwnd = unsafe { GetActiveWindow() };
        if hwnd.is_null() {
            hwnd = unsafe { GetForegroundWindow() };
        }
        if !hwnd.is_null() {
            let ok = unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), 0x494E_4B31, 0) };
            if ok != 0 {
                // Disable legacy WM_TOUCH so Windows delivers native WM_POINTER* for pen & touch
                unsafe {
                    let _ = UnregisterTouchWindow(hwnd);
                }
                HOOKED.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn current_pressure() -> f32 {
        f32::from_bits(PRESSURE_BITS.load(Ordering::Relaxed))
    }

    pub fn is_eraser_active() -> bool {
        let f = PEN_FLAGS.load(Ordering::Relaxed);
        (f & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED)) != 0
    }

    pub fn is_barrel_active() -> bool {
        (PEN_FLAGS.load(Ordering::Relaxed) & PEN_FLAG_BARREL) != 0
    }

    pub fn is_pen_recent() -> bool {
        let last = LAST_PEN_MS.load(Ordering::Relaxed);
        last > 0 && now_ms().saturating_sub(last) <= 300
    }

    pub fn is_pen_pointer(touch_id: u64) -> bool {
        let last_id = LAST_PEN_POINTER_ID.load(Ordering::Relaxed);
        touch_id != 0 && touch_id == last_id && is_pen_recent()
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn install_hook_once() {}
    pub fn current_pressure() -> f32 { 0.65 }
    pub fn is_eraser_active() -> bool { false }
    pub fn is_barrel_active() -> bool { false }
    pub fn is_pen_recent() -> bool { false }
    pub fn is_pen_pointer(_touch_id: u64) -> bool { false }
}

pub use imp::{
    current_pressure, install_hook_once, is_barrel_active, is_eraser_active, is_pen_pointer,
    is_pen_recent,
};
