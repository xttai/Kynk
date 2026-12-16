use super::run;
use std::{io, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::timeout,
};

pub async fn with_server<F, Fut>(
    exe: &Path,
    transport: u64,
    apk: &Path,
    token: &str,
    session: F,
) -> io::Result<()>
where
    F: FnOnce(u16) -> Fut,
    Fut: std::future::Future<Output = io::Result<()>>,
{
    if token.len() != 32 || !token.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let id = transport.to_string();
    let local = apk
        .to_str()
        .filter(|_| apk.is_file())
        .ok_or_else(|| io::Error::other("缺少 rustinput-server.apk，请先构建 Android Server"))?;
    let name = format!("ri_{}", &token[..16]);
    let remote = format!("/data/local/tmp/{name}.apk");
    let mut port = None;
    let result = async {
        run(exe, &["-t", &id, "push", local, &remote]).await?;
        let mut cmd = Command::new(exe);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000);
        let mut child = cmd
            .kill_on_drop(true)
            .env_remove("ADB_SERVER_SOCKET")
            .env_remove("ANDROID_ADB_SERVER_ADDRESS")
            .env_remove("ANDROID_ADB_SERVER_PORT")
            .env_remove("ANDROID_SERIAL")
            .args([
                "-t",
                &id,
                "shell",
                "-T",
                &format!("CLASSPATH={remote} app_process / dev.rustinput.server.Server"),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(format!("{token}\n").as_bytes()).await?;
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        timeout(Duration::from_secs(7), async {
            while let Some(line) = output.next_line().await? {
                if line == "READY" {
                    return Ok::<(), io::Error>(());
                }
            }
            Err(io::Error::other(
                "手机端 Server 启动失败，请检查 USB 调试授权",
            ))
        })
        .await??;
        let p = run(
            exe,
            &[
                "-t",
                &id,
                "forward",
                "tcp:0",
                &format!("localabstract:{name}"),
            ],
        )
        .await?
        .parse::<u16>()
        .map_err(|_| io::Error::other("无法建立 ADB 转发"))?;
        port = Some(p);
        let result = session(p).await;
        drop(stdin);
        let _ = timeout(Duration::from_millis(800), child.wait()).await;
        result
    }
    .await;
    if let Some(p) = port {
        let _ = run(
            exe,
            &["-t", &id, "forward", "--remove", &format!("tcp:{p}")],
        )
        .await;
    }
    let clean = run(exe, &["-t", &id, "shell", "rm", "-f", &remote]).await;
    result.and(clean.map(|_| ()))
}
