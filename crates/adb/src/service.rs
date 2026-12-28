//! Stop only a server belonging to this installation. Never start adb to query it.
use std::{
    io::{self, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    time::Duration,
};
use windows_sys::Win32::{Foundation::*, NetworkManagement::IpHelper::*, System::Threading::*};

fn owner(server_port: u16, port: u16) -> io::Result<u32> {
    let mut table = vec![0u32; 1024];
    loop {
        let mut bytes = (table.len() * 4) as u32;
        // SAFETY: the buffer is DWORD aligned and its actual byte length is passed.
        let status = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut bytes,
                0,
                2,
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            table.resize((bytes as usize).div_ceil(4), 0);
            continue;
        }
        if status != NO_ERROR {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let count = table[0] as usize;
        if count > (table.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // SAFETY: validated array count following the DWORD header.
        let rows = unsafe {
            std::slice::from_raw_parts(table[1..].as_ptr().cast::<MIB_TCPROW_OWNER_PID>(), count)
        };
        let local = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
        return rows
            .iter()
            .find(|r| {
                r.dwLocalAddr == local
                    && r.dwRemoteAddr == local
                    && u16::from_be(r.dwLocalPort as u16) == server_port
                    && u16::from_be(r.dwRemotePort as u16) == port
            })
            .map(|r| r.dwOwningPid)
            .ok_or_else(|| io::Error::other("无法确认 ADB 服务归属"));
    }
}

fn matches_installation(path: &Path, root: &Path) -> bool {
    let expected = root.join("platform-tools/adb.exe");
    matches!((path.canonicalize(),expected.canonicalize()),(Ok(a),Ok(b)) if a==b)
}

/// Final process exit only. Ordinary stop/start must remain reversible.
pub fn shutdown_bundled(root: &Path) -> io::Result<bool> {
    *super::EXITING.write().unwrap() = true;
    stop_bundled(root)
}

pub fn stop_bundled(root: &Path) -> io::Result<bool> {
    stop_at(root, 5037)
}

fn stop_at(root: &Path, port: u16) -> io::Result<bool> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut socket = match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => return Ok(true),
        Err(e) => return Err(e),
    };
    let pid = owner(port, socket.local_addr()?.port())?;
    // SAFETY: this handle is used only for path verification and waiting for exit.
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let result = (|| {
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        if unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let path = PathBuf::from(std::ffi::OsString::from_wide(&path[..len as usize]));
        if !matches_installation(&path, root) {
            return Ok(false);
        }
        // Send the ADB shutdown request on the very socket whose owner was checked.
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
        socket.write_all(b"0009host:kill")?;
        if unsafe { WaitForSingleObject(process, 5000) } != WAIT_OBJECT_0 {
            return Err(io::Error::other("ADB 未及时退出"));
        }
        Ok(true)
    })();
    unsafe {
        CloseHandle(process);
    }
    result
}

#[test]
fn rejects_unrelated_program() {
    let exe = std::env::current_exe().unwrap();
    assert!(!matches_installation(&exe, exe.parent().unwrap()));
}

#[test]
fn isolated_server_shutdown() {
    use std::{
        io::{BufRead, BufReader, Read},
        net::TcpListener,
        process::{Command, Stdio},
    };
    // Run a test listener on an ephemeral port. Never contact the user's ADB.
    const CHILD: &str = "KYNK_TEST_ADB_LISTENER";
    if std::env::var_os(CHILD).is_some() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        println!("port={}", listener.local_addr().unwrap().port());
        let (mut other, _) = listener.accept().unwrap();
        other
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        assert_eq!(other.read(&mut [0]).unwrap(), 0);
        let (mut own, _) = listener.accept().unwrap();
        own.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut request = [0; 13];
        own.read_exact(&mut request).unwrap();
        assert_eq!(&request, b"0009host:kill");
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let exe = root.path().join("platform-tools/adb.exe");
    std::fs::create_dir(exe.parent().unwrap()).unwrap();
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let mut child = Command::new(exe)
        .args([
            "--exact",
            "service::isolated_server_shutdown",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let port = output
        .by_ref()
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix("port=")?.parse::<u16>().ok());
    let stopped = port.map(|port| {
        let other = stop_at(&root.path().join("unrelated"), port);
        let own = stop_at(root.path(), port);
        (other, own)
    });
    let status = child.try_wait().unwrap();
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(
        matches!(stopped, Some((Ok(false), Ok(true)))),
        "{stopped:?}"
    );
    assert!(status.is_some_and(|s| s.success()));
}
