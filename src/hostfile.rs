//! What the host's files need beyond std, and in the same way on each host: locks that
//! leave the file readable, and which file an open one is.

use std::fs::{File, TryLockError};
#[cfg(windows)]
use std::io;

/// Takes the lock on a file for this process alone, if no one has it. Let go when the
/// file is closed.
pub fn try_lock(file: &File) -> Result<(), TryLockError> {
    #[cfg(not(windows))]
    return file.try_lock();
    #[cfg(windows)]
    lock(file, true)
}

/// As `try_lock`, along with others that share it.
pub fn try_lock_shared(file: &File) -> Result<(), TryLockError> {
    #[cfg(not(windows))]
    return file.try_lock_shared();
    #[cfg(windows)]
    lock(file, false)
}

/// Windows keeps everyone else from reading what is locked, and std locks the whole
/// file: no one could read whose lock it is, which its holder writes there. So this
/// locks one byte, far past the end of any file.
#[cfg(windows)]
fn lock(file: &File, alone: bool) -> Result<(), TryLockError> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, ERROR_LOCK_VIOLATION};
    use windows_sys::Win32::Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx};
    use windows_sys::Win32::System::IO::OVERLAPPED;
    let mut at = OVERLAPPED::default();
    at.Anonymous.Anonymous.OffsetHigh = 0x4000_0000;
    let flags = LOCKFILE_FAIL_IMMEDIATELY | if alone { LOCKFILE_EXCLUSIVE_LOCK } else { 0 };
    if unsafe { LockFileEx(file.as_raw_handle(), flags, 0, 1, 0, &mut at) } != 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error().map(|e| e as u32) {
        Some(ERROR_LOCK_VIOLATION | ERROR_IO_PENDING) => Err(TryLockError::WouldBlock),
        _ => Err(TryLockError::Error(e)),
    }
}

/// The volume an open file is on and its number there, which no other file has while
/// it is open. Not its creation time: a file made where another just was is given that
/// one's.
#[cfg(windows)]
pub fn id(file: &File) -> io::Result<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut i) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((i.dwVolumeSerialNumber as u64, (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64))
}
