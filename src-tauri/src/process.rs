use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::process::Command;

/// Windows creation flag that suppresses flashing console windows for subprocesses.
#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Constructs a `tokio::process::Command` with console window suppression on Windows.
/// Always pass arguments via `.arg(...)` / `.args(...)` rather than a shell string.
pub fn build_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    // Attach null stdin so GUI subprocesses (`windows_subsystem = "windows"`) never fail on invalid stdin handles.
    cmd.stdin(std::process::Stdio::null());
    // Ensure Python-based CLIs (yt-dlp) always use UTF-8 on piped Windows stdio.
    cmd.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.as_std_mut().creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Default)]
struct ActiveJobInner {
    active: bool,
    pid: Option<u32>,
    cancelled: Arc<AtomicBool>,
}

/// Shared Tauri state tracking the active yt-dlp/ffmpeg job so the user can cancel cleanly.
#[derive(Default)]
pub struct ActiveJobState {
    inner: Mutex<ActiveJobInner>,
}

/// RAII guard that releases the active job lock when a conversion command returns or errors.
pub struct JobGuard<'a> {
    state: &'a ActiveJobState,
}

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.state.inner.lock() {
            inner.active = false;
            inner.pid = None;
        }
    }
}

impl ActiveJobState {
    /// Reserves the active job slot and returns a guard plus its cancellation token.
    pub fn begin_job(&self) -> Result<(JobGuard<'_>, Arc<AtomicBool>), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| "Internal job tracker lock poisoned.".to_string())?;

        if inner.active {
            return Err("Another conversion is already running. Cancel it or wait for it to finish.".into());
        }

        let token = Arc::new(AtomicBool::new(false));
        inner.active = true;
        inner.pid = None;
        inner.cancelled = Arc::clone(&token);

        Ok((JobGuard { state: self }, token))
    }

    /// Stores (or clears) the PID of the currently running child process.
    pub fn set_pid(&self, pid: Option<u32>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.pid = pid;
        }
    }

    /// Marks the active job as cancelled and terminates its process tree on Windows.
    pub fn cancel_active(&self) -> Result<bool, String> {
        let (was_active, pid) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| "Internal job tracker lock poisoned.".to_string())?;

            if !inner.active {
                return Ok(false);
            }

            inner.cancelled.store(true, Ordering::SeqCst);
            (true, inner.pid)
        };

        if let Some(target_pid) = pid {
            kill_process_tree(target_pid);
        }

        Ok(was_active)
    }
}

/// Terminates the spawned `yt-dlp` process and any child `ffmpeg` processes.
fn kill_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .output();
    }
}

/// Decodes a single raw output line from a subprocess without ever failing on invalid UTF-8.
/// On Windows, bundled Python tools like `yt-dlp.exe` can emit CP1252 bytes (e.g. `0x96` for `–`)
/// over piped stdio; using `BufReader::lines()` would return `InvalidData`, close the pipe, and
/// trigger `[Errno 22] Invalid argument` inside `yt-dlp`.
pub fn decode_output_bytes(bytes: &[u8]) -> String {
    let trimmed = bytes
        .iter()
        .copied()
        .rev()
        .skip_while(|&b| b == b'\n' || b == b'\r')
        .collect::<Vec<u8>>();
    let slice: Vec<u8> = trimmed.into_iter().rev().collect();

    if let Ok(utf8) = std::str::from_utf8(&slice) {
        return utf8.to_string();
    }

    let mut out = String::with_capacity(slice.len());
    for b in slice {
        let ch = match b {
            0x00..=0x7F => b as char,
            0x80 => '€',
            0x82 => '‚',
            0x83 => 'ƒ',
            0x84 => '„',
            0x85 => '…',
            0x86 => '†',
            0x87 => '‡',
            0x88 => 'ˆ',
            0x89 => '‰',
            0x8A => 'Š',
            0x8B => '‹',
            0x8C => 'Œ',
            0x8E => 'Ž',
            0x91 => '‘',
            0x92 => '’',
            0x93 => '“',
            0x94 => '”',
            0x95 => '•',
            0x96 => '–',
            0x97 => '—',
            0x98 => '˜',
            0x99 => '™',
            0x9A => 'š',
            0x9B => '›',
            0x9C => 'œ',
            0x9E => 'ž',
            0x9F => 'Ÿ',
            0xA0..=0xFF => b as char,
            _ => ' ',
        };
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_cp1252_en_dash_without_failing() {
        let raw = b"Moe Shop \x96 TIMEOUT\r\n";
        assert_eq!(decode_output_bytes(raw), "Moe Shop – TIMEOUT");
    }
}
