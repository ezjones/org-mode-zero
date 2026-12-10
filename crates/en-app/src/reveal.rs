//! Reveal a file in the system file manager (#115). The argv is a pure function so it is tested on every
//! platform without spawning; spawning never writes any file.
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

/// The platform this binary runs on.
pub fn current_os() -> Os {
    if cfg!(target_os = "windows") {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::MacOs
    } else {
        Os::Linux
    }
}

/// The menu label for the platform's file manager.
pub fn label(os: Os) -> &'static str {
    match os {
        Os::Windows => "Reveal in File Explorer",
        Os::MacOs => "Reveal in Finder",
        Os::Linux => "Open Containing Folder",
    }
}

/// The program and arguments that reveal `path`: Explorer and Finder select it, Linux opens its folder.
pub fn argv(os: Os, path: &Path) -> Vec<String> {
    let p = path.to_string_lossy().into_owned();
    match os {
        Os::Windows => vec!["explorer.exe".into(), format!("/select,{p}")],
        Os::MacOs => vec!["open".into(), "-R".into(), p],
        Os::Linux => {
            let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
            vec!["xdg-open".into(), dir.to_string_lossy().into_owned()]
        }
    }
}

/// The program and arguments that open `target` (a URL or a path) with the system's default application.
pub fn open_argv(os: Os, target: &str) -> Vec<String> {
    let prog = match os {
        Os::Windows => "explorer.exe",
        Os::MacOs => "open",
        Os::Linux => "xdg-open",
    };
    vec![prog.into(), target.into()]
}

type Opener = Box<dyn Fn(&[String]) -> Result<(), String>>;

thread_local! {
    static OPENER: std::cell::RefCell<Option<Opener>> = const { std::cell::RefCell::new(None) };
}

/// Replaces the runner every open and reveal goes through (tests record argv and spawn nothing).
/// It is per thread: the UI thread's runner is the one that counts.
pub fn set_opener(f: Opener) {
    OPENER.with(|o| *o.borrow_mut() = Some(f));
}

/// Back to spawning for real.
pub fn reset_opener() {
    OPENER.with(|o| *o.borrow_mut() = None);
}

/// Runs `argv` through the injected opener, or spawns it detached.
pub fn run(argv: &[String]) -> Result<(), String> {
    OPENER.with(|o| match o.borrow().as_ref() {
        Some(f) => f(argv),
        None => spawn(argv),
    })
}

/// Spawns `argv` detached (stdio closed, reaped on a thread). Only a failure to start is an error:
/// Explorer exits with 1 even when it worked.
pub fn spawn(argv: &[String]) -> Result<(), String> {
    let (prog, args) = argv.split_first().ok_or_else(|| "empty command".to_string())?;
    let mut child = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
