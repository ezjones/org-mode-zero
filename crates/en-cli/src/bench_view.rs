use org_core::{Defaults, Document, Startup};
use org_view::{classify, InitialFold, Styler, View};
use std::time::Instant;

fn median(mut f: impl FnMut() -> f64) -> f64 {
    let mut v: Vec<f64> = (0..20).map(|_| f()).collect();
    v.sort_by(f64::total_cmp);
    v[10]
}

fn ms<R>(f: impl FnOnce() -> R) -> f64 {
    let t = Instant::now();
    std::hint::black_box(f());
    t.elapsed().as_secs_f64() * 1e3
}

/// Prints classify, row build, global cycle and cold 60-row viewport timings (median of 20).
pub fn run(file: &str) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let doc = Document::parse(text, &Defaults::default());
    let lines = classify(&doc);
    let initial = || InitialFold::Startup(Startup::ShowAll);
    let classify_ms = median(|| ms(|| classify(&doc)));
    let rows_ms = median(|| ms(|| View::new(&doc, &lines, initial())));
    let mut view = View::new(&doc, &lines, initial());
    let cycle_ms = median(|| ms(|| view.cycle_global(&doc, &lines)));
    let view = View::new(&doc, &lines, initial());
    let n = view.rows().len();
    let mid = n / 2;
    let rows = &view.rows()[mid..(mid + 60).min(n)];
    let viewport_ms = median(|| {
        let mut st = Styler::new();
        ms(|| {
            for r in rows {
                std::hint::black_box(st.line(&doc, &lines, r, None));
            }
        })
    });
    println!(
        "classify {classify_ms:.2} ms, rows {rows_ms:.2} ms, global cycle {cycle_ms:.2} ms, viewport {viewport_ms:.2} ms"
    );
    Ok(())
}
