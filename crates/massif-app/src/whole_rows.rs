//! On a computer with two graphics cards, NVIDIA's driver hands the window's
//! picture to the card the screen is on with its height rounded up to a
//! multiple of 4, then squeezed back into the window: one to three rows of
//! pixels go missing, and text there looks cut (measured on an RTX 5060
//! Laptop beside a Radeon 780M, with Vulkan and Direct3D 12 alike). Massif's
//! windows then keep a drawing area a multiple of 4 pixels high.

use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{CallWindowProcW, EnumThreadWindows, GWLP_WNDPROC, GetPropW, GetWindowLongPtrW, IsWindowVisible, RemovePropW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetPropW, SetWindowLongPtrW, SetWindowPos, WM_NCCALCSIZE, WM_NCDESTROY, WNDPROC};
use windows_sys::w;

const NVIDIA: u32 = 0x10DE;
/// Where a window keeps the procedure it had before.
const BEFORE: windows_sys::core::PCWSTR = w!("massif whole rows");

/// Set by [`start`] where the windows need it.
static ON: AtomicBool = AtomicBool::new(false);

/// Has [`keep`] do its work if this computer needs it (see [`needed`]), and
/// says whether it does.
pub fn start(vendor: u32, others: impl IntoIterator<Item = u32>) -> bool {
    let on = needed(vendor, others);
    ON.store(on, Ordering::Relaxed);
    on
}

/// Whether the card drawing (its vendor) is an NVIDIA one beside another
/// maker's: `others`, the vendors of the hardware cards found.
fn needed(vendor: u32, others: impl IntoIterator<Item = u32>) -> bool {
    vendor == NVIDIA && others.into_iter().any(|v| v != NVIDIA)
}

/// The windows this thread shows keep whole rows from now on; those that do
/// already are left alone.
pub fn keep() {
    if ON.load(Ordering::Relaxed) {
        unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(each), 0) };
    }
}

unsafe extern "system" fn each(window: HWND, _: LPARAM) -> windows_sys::core::BOOL {
    unsafe {
        if IsWindowVisible(window) == 0 || !GetPropW(window, BEFORE).is_null() {
            return 1;
        }
        // Kept before ours is in: it is called from then on.
        let before = GetWindowLongPtrW(window, GWLP_WNDPROC);
        if before != 0 && SetPropW(window, BEFORE, before as _) != 0 {
            SetWindowLongPtrW(window, GWLP_WNDPROC, procedure as *const () as isize);
            // Its drawing area worked out again.
            SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    1
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let before = if message == WM_NCDESTROY { RemovePropW(window, BEFORE) } else { GetPropW(window, BEFORE) };
        let before: WNDPROC = std::mem::transmute(before);
        let result = CallWindowProcW(before, window, message, w, l);
        if message == WM_NCCALCSIZE && l != 0 {
            // A RECT, or the NCCALCSIZE_PARAMS that starts with it.
            trim(&mut *(l as *mut RECT));
        }
        result
    }
}

fn trim(area: &mut RECT) {
    area.bottom -= (area.bottom - area.top).max(0) % 4;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_keep_whole_rows_beside_another_makers_card_only() {
        let height = |h| {
            let mut r = RECT { left: 0, top: 31, right: 10, bottom: 31 + h };
            trim(&mut r);
            r.bottom - r.top
        };
        assert_eq!([1111, 1108, 1002, 801, 3, 0].map(height), [1108, 1108, 1000, 800, 0, 0]);
        assert!(needed(NVIDIA, [NVIDIA, 0x1002]) && needed(NVIDIA, [0x8086]));
        assert!(!needed(NVIDIA, [NVIDIA]) && !needed(0x1002, [NVIDIA, 0x1002]));
    }
}
