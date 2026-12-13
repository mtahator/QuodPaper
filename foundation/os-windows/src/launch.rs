//! Which program started this one: written to the log at start-up, so a file opened at launch
//! can be traced to what passed it (a shortcut, Explorer, another app).

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// The program file name of the process that started this one, if it is still running.
#[must_use]
#[allow(unsafe_code)]
pub fn parent_program() -> Option<String> {
    let me = std::process::id();
    // SAFETY: a snapshot of the process list; the handle is checked and closed below.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut entries = Vec::new();
    // SAFETY: an all-zero PROCESSENTRY32W is valid; dwSize is set as the API requires.
    let mut e: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    e.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
    // SAFETY: `snap` is a valid snapshot handle and `e` a properly sized entry.
    let mut ok = unsafe { Process32FirstW(snap, &raw mut e) } != 0;
    while ok {
        let len = e
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(e.szExeFile.len());
        entries.push((
            e.th32ProcessID,
            e.th32ParentProcessID,
            String::from_utf16_lossy(&e.szExeFile[..len]),
        ));
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap, &raw mut e) } != 0;
    }
    // SAFETY: `snap` came from CreateToolhelp32Snapshot and is closed once.
    unsafe { CloseHandle(snap) };
    let parent = entries.iter().find(|(pid, _, _)| *pid == me)?.1;
    entries
        .into_iter()
        .find(|(pid, _, _)| *pid == parent)
        .map(|(_, _, name)| name)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_program_that_started_the_tests_is_found() {
        // cargo (or a test runner) starts the test binary.
        assert!(super::parent_program().is_some_and(|n| !n.is_empty()));
    }
}
