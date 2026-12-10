//! `en-cli bench-search ROOT QUERY…`: builds the search corpus from the index (no cache) and times queries.
use en_search::load::build;
use en_search::text::{LIMIT, query};
use org_index::{Index, IndexOptions};
use std::path::PathBuf;
use std::time::Instant;

const USAGE: &str = "usage: en-cli bench-search <root> <query>...";
/// Size of one token, in bytes (`Tok` is four `u32`).
const TOK_BYTES: usize = 16;

pub fn run(args: &[String]) -> Result<(), String> {
    let (root, queries) = args.split_first().ok_or(USAGE)?;
    if queries.is_empty() {
        return Err(USAGE.into());
    }
    let root = PathBuf::from(root);
    let opts = IndexOptions {
        root: root.clone(),
        cache_dir: None,
        defaults: Default::default(),
        plain_stamps: false,
    };
    let (index, _) = Index::open(&opts).map_err(|e| format!("{}: {e}", root.display()))?;
    let files: Vec<(PathBuf, String)> = index
        .files
        .values()
        .map(|f| {
            let stem = f
                .rel_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            (f.rel_path.clone(), f.title.clone().unwrap_or(stem))
        })
        .collect();
    let (corpus, stats) = build(&root, &files);
    println!(
        "corpus {} files {:.1} MB in {} ms",
        stats.files,
        stats.bytes as f64 / 1e6,
        stats.ms
    );
    let resident = corpus.bytes() + corpus.tokens() * TOK_BYTES;
    println!("resident ~{} MB", (resident as f64 / 1e6).round() as u64);
    for q in queries {
        let hits = query(&corpus, q, LIMIT).len();
        let mut t: Vec<f64> = (0..9)
            .map(|_| {
                let s = Instant::now();
                std::hint::black_box(query(&corpus, q, LIMIT));
                s.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        t.sort_by(f64::total_cmp);
        println!("\"{q}\": {hits} hits, median {:.1} ms of 9", t[4]);
    }
    Ok(())
}
