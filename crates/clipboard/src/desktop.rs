use std::{io, ptr};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{DataExchange::*, Memory::*},
};
const TEXT: u32 = 13;
pub async fn sync_once(
    owner: isize,
    seq: &mut u32,
    link: &mut super::wire::Link,
    enabled: impl Fn() -> bool,
) -> io::Result<()> {
    if !enabled() {
        return Ok(());
    }
    let mut outgoing = None;
    if sequence() != *seq {
        match read(owner) {
            Ok((next, text)) => {
                *seq = next;
                outgoing = text;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e),
        }
    }
    if !enabled() {
        return Ok(());
    }
    if let Some(text) = link.exchange(outgoing.as_deref().unwrap_or("")).await? {
        for _ in 0..8 {
            if !enabled() {
                break;
            }
            match write(owner, *seq, &text) {
                Ok(next) => {
                    if let Some(n) = next {
                        *seq = n;
                    }
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await
                }
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}
struct Open;
impl Open {
    fn acquire(owner: isize) -> io::Result<Self> {
        // The owner is the main window, never a pointer dereferenced by Rust.
        if unsafe { OpenClipboard(owner as _) } == 0 {
            Err(io::ErrorKind::WouldBlock.into())
        } else {
            Ok(Self)
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn read(owner: isize) -> io::Result<(u32, Option<String>)> {
    let _lock = Open::acquire(owner)?;
    let seq = sequence();
    // The clipboard remains locked for the entire lifetime of the borrowed handle.
    unsafe {
        for name in [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ] {
            let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
            let fmt = RegisterClipboardFormatW(wide.as_ptr());
            if fmt != 0 && IsClipboardFormatAvailable(fmt) != 0 {
                return Ok((seq, None));
            }
        }
        if IsClipboardFormatAvailable(TEXT) == 0 {
            return Ok((seq, None));
        }
        let h = GetClipboardData(TEXT);
        if h.is_null() {
            return Ok((seq, None));
        }
        let count = GlobalSize(h) / 2;
        if count == 0 || count > super::LIMIT + 8 {
            return Ok((seq, None));
        }
        let p = GlobalLock(h).cast::<u16>();
        if p.is_null() {
            return Ok((seq, None));
        }
        let buf = std::slice::from_raw_parts(p, count);
        let text = buf
            .iter()
            .position(|&v| v == 0)
            .and_then(|end| String::from_utf16(&buf[..end]).ok());
        GlobalUnlock(h);
        Ok((
            sequence(),
            text.filter(|s| !s.is_empty() && s.len() <= super::LIMIT),
        ))
    }
}

pub fn write(owner: isize, expected: u32, text: &str) -> io::Result<Option<u32>> {
    if text.is_empty() || text.len() > super::LIMIT || text.contains('\0') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let data: Vec<_> = text.encode_utf16().chain([0]).collect();
    let _lock = Open::acquire(owner)?;
    if sequence() != expected {
        return Ok(None);
    }
    // Windows owns the movable allocation only after SetClipboardData succeeds.
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        let p = GlobalLock(h).cast::<u16>();
        if !p.is_null() {
            ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(h);
            if EmptyClipboard() != 0 && !SetClipboardData(TEXT, h).is_null() {
                drop(_lock);
                return Ok(Some(sequence()));
            }
        }
        GlobalFree(h);
        Err(io::Error::other("写入复制文本失败"))
    }
}
