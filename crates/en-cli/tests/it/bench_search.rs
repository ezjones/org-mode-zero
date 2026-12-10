use std::process::Command;

#[test]
fn bench_search_prints_lines() {
    let en = env!("CARGO_BIN_EXE_orgsidian-cli");
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("fx");
    let g = Command::new(en)
        .args(["gen-fixtures", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(g.status.success(), "{g:?}");
    let o = Command::new(en)
        .args(["bench-search", out.to_str().unwrap(), "roof"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines.len(), 3, "{s}");
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    // corpus N files N.N MB in N ms
    let p: Vec<&str> = lines[0].split(' ').collect();
    assert!(
        p.len() == 8
            && p[0] == "corpus"
            && digits(p[1])
            && p[2] == "files"
            && p[4] == "MB"
            && p[5] == "in"
            && digits(p[6])
            && p[7] == "ms",
        "{}",
        lines[0]
    );
    let (a, b) = p[3].split_once('.').expect("N.N");
    assert!(digits(a) && digits(b), "{}", lines[0]);
    // resident ~N MB
    let r = lines[1]
        .strip_prefix("resident ~")
        .and_then(|t| t.strip_suffix(" MB"))
        .unwrap_or("");
    assert!(digits(r), "{}", lines[1]);
    // "roof": N hits, median N.N ms of 9
    let q = lines[2]
        .strip_prefix("\"roof\": ")
        .and_then(|t| t.strip_suffix(" ms of 9"))
        .unwrap_or("");
    let (hits, med) = q.split_once(" hits, median ").unwrap_or(("", ""));
    let (a, b) = med.split_once('.').unwrap_or(("", ""));
    assert!(digits(hits) && digits(a) && digits(b), "{}", lines[2]);
}
