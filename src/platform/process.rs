//! Process launch and the process list. The panel never builds a shell command line itself
//! except as text the user typed.

use std::io;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub user: String,
    pub memory: u64,
}

pub(crate) fn open_help_url(url: &str) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::process::Stdio;
        let (program, args) = super::fs::open_helper_command(Path::new(url));
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = url;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "URL activation is unavailable on this platform",
        ))
    }
}

pub fn shell_program() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string())
    }
    #[cfg(not(windows))]
    {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
    }
}

pub fn shell_flag() -> &'static str {
    if cfg!(windows) {
        "/C"
    } else {
        "-c"
    }
}

pub fn run_inherit(command: &str, cwd: &Path) -> io::Result<i32> {
    run_with_directory_stack(command, cwd, None)
}

pub fn run_with_directory_stack(command: &str, cwd: &Path, stack_top: Option<&Path>) -> io::Result<i32> {
    let mut cmd = Command::new(shell_program());
    if let Some(top) = stack_top { cmd.env("FARDIRSTACK", top); }
    cmd.arg(shell_flag()).arg(command).current_dir(cwd);
    cmd.status().map(exit_code)
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128 + signal;
    }
    status.code().unwrap_or(1)
}

pub fn run_program(path: &Path, cwd: &Path) -> io::Result<i32> {
    run_program_with_stack(path, cwd, None)
}

pub(crate) fn run_program_with_stack(
    path: &Path,
    cwd: &Path,
    stack_top: Option<&Path>,
) -> io::Result<i32> {
    let run = |cmd: &mut Command| {
        if let Some(top) = stack_top {
            cmd.env("FARDIRSTACK", top);
        }
        cmd.current_dir(cwd).status().map(exit_code)
    };
    let result = run(&mut Command::new(path));
    #[cfg(unix)]
    if result
        .as_ref()
        .is_err_and(|e| e.raw_os_error() == Some(libc::ENOEXEC))
    {
        return run(Command::new("/bin/sh").arg(path));
    }
    result
}

pub fn run_args(program: &str, args: &[String], cwd: &Path) -> io::Result<i32> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(cwd);
    let status = cmd.status()?;
    Ok(status.code().unwrap_or(1))
}

pub fn list() -> Vec<ProcessInfo> {
    backend::list()
}

pub fn terminate(pid: u32) -> io::Result<()> {
    backend::terminate(pid)
}

#[cfg(target_os = "linux")]
mod backend {
    use super::ProcessInfo;
    use std::io;

    pub fn list() -> Vec<ProcessInfo> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return out;
        };
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().to_string();
            let Ok(pid) = name.parse::<u32>() else {
                continue;
            };
            let comm = std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .unwrap_or_default()
                .trim()
                .to_string();
            if comm.is_empty() {
                continue;
            }
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
            let mut user = String::new();
            let mut memory = 0u64;
            for line in status.lines() {
                if let Some(rest) = line.strip_prefix("Uid:") {
                    if let Some(uid) = rest.split_whitespace().next() {
                        user = uid_name(uid);
                    }
                } else if let Some(rest) = line.strip_prefix("VmRSS:") {
                    if let Some(kb) = rest.split_whitespace().next() {
                        memory = kb.parse::<u64>().unwrap_or(0) * 1024;
                    }
                }
            }
            out.push(ProcessInfo {
                pid,
                name: comm,
                user,
                memory,
            });
        }
        out.sort_by(|a, b| a.pid.cmp(&b.pid));
        out
    }

    fn uid_name(uid: &str) -> String {
        let Ok(text) = std::fs::read_to_string("/etc/passwd") else {
            return uid.to_string();
        };
        for line in text.lines() {
            let mut cols = line.split(':');
            let name = cols.next().unwrap_or("");
            let _ = cols.next();
            let id = cols.next().unwrap_or("");
            if id == uid {
                return name.to_string();
            }
        }
        uid.to_string()
    }

    pub fn terminate(pid: u32) -> io::Result<()> {
        let status = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("kill {pid} failed")))
        }
    }
}

#[cfg(target_os = "macos")]
mod backend {
    use super::ProcessInfo;
    use std::io;

    pub fn list() -> Vec<ProcessInfo> {
        parse_ps(&["-ax", "-o", "pid=,user=,rss=,comm="])
    }

    pub fn parse_ps(args: &[&str]) -> Vec<ProcessInfo> {
        let Ok(output) = std::process::Command::new("ps").args(args).output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(pid) = parts.next().and_then(|s| s.parse().ok()) else {
                continue;
            };
            let user = parts.next().unwrap_or("").to_string();
            let rss = parts
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let name = parts.collect::<Vec<_>>().join(" ");
            out.push(ProcessInfo {
                pid,
                name,
                user,
                memory: rss * 1024,
            });
        }
        out
    }

    pub fn terminate(pid: u32) -> io::Result<()> {
        let status = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("kill failed"))
        }
    }
}

#[cfg(windows)]
mod backend {
    use super::ProcessInfo;
    use std::io;

    pub fn list() -> Vec<ProcessInfo> {
        let Ok(output) = std::process::Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()
        else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut out = Vec::new();
        for line in text.lines() {
            let cols = split_csv(line);
            if cols.len() < 5 {
                continue;
            }
            let name = cols[0].clone();
            let Ok(pid) = cols[1].parse::<u32>() else {
                continue;
            };
            let mem = cols[4]
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
                * 1024;
            let user = if cols.len() > 6 {
                cols[6].clone()
            } else {
                String::new()
            };
            out.push(ProcessInfo {
                pid,
                name,
                user,
                memory: mem,
            });
        }
        out
    }

    fn split_csv(line: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut in_q = false;
        for c in line.chars() {
            match c {
                '"' => in_q = !in_q,
                ',' if !in_q => {
                    out.push(std::mem::take(&mut cur));
                }
                _ => cur.push(c),
            }
        }
        out.push(cur);
        out
    }

    pub fn terminate(pid: u32) -> io::Result<()> {
        let status = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("taskkill failed"))
        }
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
mod backend {
    use super::ProcessInfo;
    use std::io;

    pub fn list() -> Vec<ProcessInfo> {
        let Ok(output) = std::process::Command::new("ps")
            .args(["-ax", "-o", "pid=,user=,rss=,comm="])
            .output()
        else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let mut out = Vec::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let Some(pid) = parts.next().and_then(|s| s.parse().ok()) else {
                continue;
            };
            let user = parts.next().unwrap_or("").to_string();
            let rss = parts
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let name = parts.collect::<Vec<_>>().join(" ");
            out.push(ProcessInfo {
                pid,
                name,
                user,
                memory: rss * 1024,
            });
        }
        out
    }

    pub fn terminate(pid: u32) -> io::Result<()> {
        let status = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("kill failed"))
        }
    }
}
