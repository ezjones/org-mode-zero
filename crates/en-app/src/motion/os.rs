//! The OS reduce-motion switch. The parser is pure and tested; the probe runs a process (or a
//! system call) and must be called off the UI thread. Any failure means full motion.

/// Parses `gsettings get org.gnome.desktop.interface enable-animations`: `false` means the user
/// wants reduced motion. Anything else (including garbage) is not reduced.
pub fn parse_gsettings_animations(out: &str) -> bool {
    out.trim() == "false"
}

/// Parses `defaults read com.apple.universalaccess reduceMotion`: `1` means reduced.
pub fn parse_defaults_reduce_motion(out: &str) -> bool {
    out.trim() == "1"
}

/// Runs `prog args` and returns its stdout, or `None` on failure or after 500 ms (the child is killed).
#[cfg(not(windows))]
fn run_with_timeout(prog: &str, args: &[&str]) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return st.success().then(|| reader.join().unwrap_or_default()),
            Ok(None) if start.elapsed() < Duration::from_millis(500) => std::thread::sleep(Duration::from_millis(10)), // gate: allowed (probe timeout, not motion)
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Whether the OS asks for reduced motion. Blocking: call from `background_spawn`, never the UI thread.
/// A failure of any kind is "not reduced".
pub fn os_reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
        let mut on: i32 = 1;
        // SAFETY: `on` is a live BOOL-sized out parameter for this query.
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as *mut _, 0) };
        ok != 0 && on == 0
    }
    #[cfg(target_os = "macos")]
    {
        run_with_timeout("defaults", &["read", "com.apple.universalaccess", "reduceMotion"])
            .is_some_and(|o| parse_defaults_reduce_motion(&o))
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        run_with_timeout("gsettings", &["get", "org.gnome.desktop.interface", "enable-animations"])
            .is_some_and(|o| parse_gsettings_animations(&o))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_probe_parses_gsettings_output() {
        assert!(!parse_gsettings_animations("true\n"));
        assert!(parse_gsettings_animations("false\n"));
        assert!(!parse_gsettings_animations("garbage"));
        assert!(!parse_gsettings_animations(""));
    }
}
