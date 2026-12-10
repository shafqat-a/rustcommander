//! Clipboard text. Each host uses its native tool so the panels stay portable.

use std::io::{self, Write};
use std::process::{Command, Stdio};

pub fn set_text(text: &str) -> io::Result<()> {
    backend::set_text(text)
}

pub fn get_text() -> io::Result<String> {
    backend::get_text()
}

#[cfg(target_os = "macos")]
mod backend {
    use super::*;

    pub fn set_text(text: &str) -> io::Result<()> {
        pipe_in("pbcopy", &[], text)
    }

    pub fn get_text() -> io::Result<String> {
        let out = Command::new("pbpaste").output()?;
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod backend {
    use super::*;

    pub fn set_text(text: &str) -> io::Result<()> {
        if pipe_in("wl-copy", &[], text).is_ok() {
            return Ok(());
        }
        if pipe_in("xclip", &["-selection", "clipboard"], text).is_ok() {
            return Ok(());
        }
        pipe_in("xsel", &["--clipboard", "--input"], text)
    }

    pub fn get_text() -> io::Result<String> {
        for (prog, args) in [
            ("wl-paste", &["--no-newline"][..]),
            ("xclip", &["-selection", "clipboard", "-o"][..]),
            ("xsel", &["--clipboard", "--output"][..]),
        ] {
            if let Ok(text) = read_helper(prog, args) {
                return Ok(text);
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no clipboard helper (wl-paste, xclip, or xsel)",
        ))
    }
    // A stalled desktop selection owner must not freeze the terminal UI.
    fn read_helper(prog: &str, args: &[&str]) -> io::Result<String> {
        use std::{io::Read, sync::mpsc, thread, time::Duration};
        let mut child = Command::new(prog)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = output.read_to_end(&mut bytes).map(|_| bytes);
            let _ = tx.send(result);
        });
        let Ok(result) = rx.recv_timeout(Duration::from_millis(750)) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::TimedOut.into());
        };
        if !child.wait()?.success() {
            return Err(io::Error::other("Clipboard is unavailable"));
        }
        Ok(String::from_utf8_lossy(&result?).into_owned())
    }
}

#[cfg(windows)]
mod backend {
    use super::*;

    pub fn set_text(text: &str) -> io::Result<()> {
        pipe_in("clip", &[], text)
    }

    pub fn get_text() -> io::Result<String> {
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", "Get-Clipboard"])
            .output()?;
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    }
}

fn pipe_in(program: &str, args: &[&str], text: &str) -> io::Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())?;
    }
    let status = child.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} exited with {status}")))
    }
}
