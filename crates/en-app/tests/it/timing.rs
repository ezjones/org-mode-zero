use en_app::timing::{format_line, median, Timing};
use en_app::parse_args;

fn args(v: &[&str]) -> Result<en_app::Args, String> {
    parse_args(v.iter().map(|s| s.to_string()))
}

#[test]
fn parses_timing_file() {
    let a = args(&["--timing", "/tmp/j.org"]).unwrap();
    assert_eq!(a.timing.as_deref(), Some(std::path::Path::new("/tmp/j.org")));
    assert!(a.files.is_empty());
    assert!(args(&["--timing"]).is_err());
    assert_eq!(args(&[]).unwrap().timing, None);
}

#[test]
fn formats_the_one_line() {
    let t = Timing { open: 120.04, first_frame: 33.0, global_cycle: 12.34, scroll_page: 4.5, caret_move: 0.96, typing: 2.04 };
    assert_eq!(
        format_line(&t),
        "open 120.0 ms, first frame 33.0 ms, global cycle 12.3 ms (median of 9), scroll page 4.5 ms (median of 20), caret move 1.0 ms (median of 20), typing 2.0 ms (median of 20)"
    );
}

#[test]
fn medians() {
    assert_eq!(median(vec![5.0, 1.0, 3.0]), 3.0);
    assert_eq!(median(vec![4.0, 1.0, 3.0, 2.0, 9.0]), 3.0);
}

#[gpui_kit::test]
fn timing_leaves_file_untouched(cx: &mut gpui_kit::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("t.org");
    let body = "* A\nbody one\nbody two\n* B\nmore\n";
    std::fs::write(&file, body).unwrap(); // gate: allowed
    let before = std::fs::metadata(&file).unwrap().modified().unwrap();
    cx.update(gpui_kit::init);
    let f = file.clone();
    let t = cx.spawn(async move |mut cx| en_app::timing::measure(f, &mut cx).await);
    cx.run_until_parked();
    let t = futures_lite_block(cx, t);
    assert!(t.typing >= 0.0);
    assert_eq!(std::fs::read(&file).unwrap(), body.as_bytes());
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), before);
}

fn futures_lite_block<T: 'static>(cx: &mut gpui_kit::TestAppContext, t: gpui_kit::Task<Result<T, String>>) -> T {
    cx.foreground_executor().block_test(t).expect("timing run")
}
