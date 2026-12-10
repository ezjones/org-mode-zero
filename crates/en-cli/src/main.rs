use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("check") if args.len() > 1 => {
            let dirs: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
            return if en_cli::check::run(&dirs) == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Some("index") if args.len() > 1 => en_cli::index::run(&args[1..]),
        Some("bench") if args.len() == 2 => en_cli::bench::run(&args[1]),
        Some("bench-search") if args.len() > 2 => en_cli::bench_search::run(&args[1..]),
        Some("bench-view") if args.len() == 2 => en_cli::bench_view::run(&args[1]),
        Some("gen-fixtures") if args.len() == 2 => en_cli::fixtures_gen::run(&args[1]),
        _ => Err("usage: en-cli check <dir>... | index <dir> [--cache-dir D] [--no-cache] | bench <file> | bench-view <file> | bench-search <root> <query>... | gen-fixtures <out-dir>".into()),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("en-cli: {e}");
            ExitCode::from(2)
        }
    }
}
