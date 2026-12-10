use std::path::Path;

/// Refuse out-dirs inside (or equal to) the user's org folders, and non-empty ones.
pub fn check_out_dir(out: &Path) -> Result<(), String> {
    let n = org_index::protect::normalize(out);
    org_index::protect::check_not_protected(out, &[]).map_err(|p| format!("refusing to write inside {p}"))?;
    if let Ok(mut rd) = std::fs::read_dir(&n) {
        if rd.next().is_some() {
            return Err(format!("refusing: {} is not empty", n.display()));
        }
    }
    Ok(())
}

pub fn run(out: &str) -> Result<(), String> {
    let dir = Path::new(out);
    check_out_dir(dir)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; // gate: allowed
    let w = |name: String, t: String| {
        std::fs::write(dir.join(name), t).map_err(|e| e.to_string()) // gate: allowed
    };
    w("journal.org".into(), org_fixtures::journal(3_500_000, 7))?;
    for (name, t) in org_fixtures::edge_cases() {
        w(format!("{name}.org"), t)?;
    }
    Ok(())
}
