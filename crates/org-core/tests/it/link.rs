use org_core::*;

fn golden(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/link")
        .join(name);
    String::from_utf8(std::fs::read(p).unwrap()).unwrap()
}

/// The path part of the `[[` link starting at `s` (after the brackets), with Org's backslash
/// escapes undone: an odd run of n backslashes before a bracket is (n-1)/2 backslashes and the
/// bracket; an even run before the closing bracket is n/2 backslashes.
fn raw_path(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '\\' {
            let mut n = 0;
            while i + n < b.len() && b[i + n] == '\\' {
                n += 1;
            }
            let next = b.get(i + n).copied();
            let bracket = matches!(next, Some(']') | Some('['));
            if bracket && n % 2 == 1 {
                out.extend(std::iter::repeat('\\').take((n - 1) / 2));
                out.push(next.unwrap());
                i += n + 1;
            } else if next == Some(']') {
                out.extend(std::iter::repeat('\\').take(n / 2));
                return out;
            } else {
                out.extend(std::iter::repeat('\\').take(n));
                i += n;
            }
        } else if b[i] == ']' {
            return out;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

fn raws(org: &str) -> Vec<String> {
    org.match_indices("[[")
        .map(|(i, _)| raw_path(&org[i + 2..]))
        .collect()
}

fn dash(s: &str) -> Option<String> {
    (s != "-").then(|| s.to_string())
}

#[test]
fn parse_matches_emacs() {
    let raws = raws(&golden("parse.org"));
    let want = golden("parse.txt");
    let want: Vec<&str> = want.lines().collect();
    assert_eq!(raws.len(), want.len(), "one golden line per link");
    assert!(want.len() >= 40);
    for (raw, line) in raws.iter().zip(&want) {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 3, "{line}");
        let expect = (
            f[0].to_string(),
            if f[1] == "-" {
                String::new()
            } else {
                f[1].to_string()
            },
            dash(f[2]),
        );
        assert_eq!(org_triple(&parse_link(raw)), expect, "link {raw:?}");
    }
}

#[test]
fn web_is_only_http_https() {
    assert_eq!(
        parse_link("https://a.org/x"),
        LinkTarget::Web("https://a.org/x".into())
    );
    assert_eq!(
        parse_link("http://a.org"),
        LinkTarget::Web("http://a.org".into())
    );
    assert_eq!(
        parse_link("mailto:a@b"),
        LinkTarget::Other {
            kind: "mailto".into(),
            rest: "a@b".into()
        }
    );
    assert_eq!(
        parse_link("ftp://a.org/f"),
        LinkTarget::Other {
            kind: "ftp".into(),
            rest: "//a.org/f".into()
        }
    );
}

#[test]
fn percent_kept_literal() {
    assert_eq!(
        parse_link("file:a%20b.org"),
        LinkTarget::File {
            path: "a%20b.org".into(),
            search: None
        }
    );
}

#[test]
fn search_matches_emacs() {
    let text = golden("search.org");
    let doc = Document::parse(text.clone(), &Defaults::default());
    let cmd = golden("search.cmd");
    let want = golden("search.txt");
    let cmds: Vec<&str> = cmd.lines().collect();
    let wants: Vec<&str> = want.lines().collect();
    assert_eq!(cmds.len(), wants.len(), "one golden line per command");
    assert!(cmds.len() >= 30);
    let line_of = |o: usize| 1 + text[..o].matches('\n').count();
    for (s, w) in cmds.iter().zip(&wants) {
        let got = find_search(&doc, s);
        if s.len() >= 2 && s.starts_with('/') && s.ends_with('/') {
            // Emacs builds an occur tree and succeeds; that is not a point we can report.
            assert!(!w.starts_with("error:"), "{s:?}: {w}");
            assert_eq!(got, Err("Regex searches are not supported yet".to_string()), "{s:?}");
        } else if let Some(msg) = w.strip_prefix("error: ") {
            assert_eq!(got, Err(msg.to_string()), "search {s:?}");
        } else {
            let (line, kind) = w.split_once(' ').unwrap();
            let (got_line, got_kind) = match got.clone() {
                Ok(SearchHit::Heading(i)) => (line_of(doc.outline.headlines[i].line_start), "heading"),
                Ok(SearchHit::Offset(o)) => (line_of(o), "text"),
                Err(e) => panic!("search {s:?}: Emacs {w}, got Err({e})"),
            };
            assert_eq!((got_line.to_string().as_str(), got_kind), (line, kind), "search {s:?}");
        }
    }
}
