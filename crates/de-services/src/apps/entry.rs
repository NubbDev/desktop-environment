use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// A secondary `[Desktop Action ...]` advertised by an application's `.desktop` file
/// (e.g. "New Window", "New Private Window", "New Empty Window").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopAction {
    pub id: String,
    pub name: String,
    pub exec: String,
}

impl DesktopAction {
    /// Launches this action detached from the shell process.
    pub fn launch(&self) -> io::Result<()> {
        spawn_exec(&self.exec)
    }
}

/// Parsed Freedesktop `.desktop` application entry reusable by App Launcher and App Dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Desktop file stem (e.g. `"firefox"`, `"discord"`, `"code"`).
    pub id: String,
    pub name: String,
    pub exec: String,
    pub icon_path: Option<PathBuf>,
    pub categories: Vec<String>,
    pub startup_wm_class: Option<String>,
    pub actions: Vec<DesktopAction>,
    pub terminal: bool,
}

impl AppEntry {
    /// Launches this application detached from the shell process.
    pub fn launch(&self) -> io::Result<()> {
        spawn_exec(&self.exec)
    }
}

/// Strips Freedesktop `%` field codes (`%u`, `%U`, `%f`, `%F`, `%i`, `%c`, `%k`, etc.)
/// and spawns the command detached via `sh -c`.
pub(crate) fn spawn_exec(exec: &str) -> io::Result<()> {
    let cleaned = strip_field_codes(exec);
    if cleaned.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty Exec command"));
    }

    Command::new("sh")
        .arg("-c")
        .arg(cleaned)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

pub(crate) fn strip_field_codes(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            match chars.peek().copied() {
                Some('%') => {
                    out.push('%');
                    chars.next();
                }
                Some(code) if code.is_ascii_alphabetic() => {
                    chars.next();
                }
                _ => out.push('%'),
            }
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
