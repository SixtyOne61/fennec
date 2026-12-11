//! The host's stdin and stdout carry DAP and nothing else. They are moved
//! to private handles that no child inherits, and the standard handles are
//! pointed at `NUL`: a stray print, or a launched program writing to the
//! standard handles it was given, cannot corrupt the protocol.

use std::fs::File;
use std::os::windows::io::{FromRawHandle, RawHandle};
use windows::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Console::{
    GetStdHandle, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::w;

/// The protocol's input and output.
pub fn take() -> std::io::Result<(File, File)> {
    let input = take_one(STD_INPUT_HANDLE)?;
    let output = take_one(STD_OUTPUT_HANDLE)?;
    Ok((input, output))
}

fn take_one(which: STD_HANDLE) -> std::io::Result<File> {
    unsafe {
        let original = GetStdHandle(which)?;
        if original.is_invalid() || original.0.is_null() {
            return Err(std::io::Error::other("no standard handle"));
        }
        let process = GetCurrentProcess();
        let mut private = HANDLE::default();
        // Not inheritable.
        DuplicateHandle(
            process,
            original,
            process,
            &mut private,
            0,
            false,
            DUPLICATE_SAME_ACCESS,
        )?;
        let nul = CreateFileW(
            w!("NUL"),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )?;
        SetStdHandle(which, nul)?;
        // The original may be inheritable: closing it keeps it out of a
        // process started with inherited handles.
        let _ = CloseHandle(original);
        Ok(File::from_raw_handle(private.0 as RawHandle))
    }
}
