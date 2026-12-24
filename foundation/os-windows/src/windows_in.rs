//! The windows inside a window.

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW};

struct Count {
    class: Vec<u16>,
    n: usize,
}

#[allow(unsafe_code)]
unsafe extern "system" fn one(window: HWND, count: LPARAM) -> i32 {
    // SAFETY: `windows_in` gives a `Count` that outlives the call, used by nothing else meanwhile.
    let count = unsafe { &mut *(count as *mut Count) };
    let mut name = [0u16; 128];
    // SAFETY: the buffer holds as many characters as are named.
    let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), 128) };
    if name[..usize::try_from(len).unwrap_or(0)] == count.class[..] {
        count.n += 1;
    }
    1
}

/// How many windows of the class `class` are inside `window` (its handle), at any depth; none when it
/// is gone.
#[allow(unsafe_code)]
#[must_use]
pub fn windows_in(window: isize, class: &str) -> usize {
    let mut count = Count {
        class: class.encode_utf16().collect(),
        n: 0,
    };
    // SAFETY: a window that is gone is only refused; `count` lives until the call returns.
    unsafe { EnumChildWindows(window as HWND, Some(one), (&raw mut count) as LPARAM) };
    count.n
}
