#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::*;

fn main() {
    let args = match en_app::parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("en-app: {e}\nusage: en-app [--root DIR] [--data-dir DIR] [--timing FILE] [--demo-script FILE] [FILE…]");
            std::process::exit(2);
        }
    };
    // A demo script is read and parsed whole before anything opens: a bad line ends the run here.
    let demo_steps = match args.demo_script.as_ref().map(|f| {
        std::fs::read_to_string(f).map_err(|e| format!("cannot read {}: {e}", f.display())).and_then(|t| en_app::demo::parse(&t))
    }) {
        Some(Err(e)) => {
            eprintln!("en-app: demo script: {e}");
            std::process::exit(2);
        }
        Some(Ok(steps)) => Some(steps),
        None => None,
    };
    gpui_kit::application().with_assets(en_app::assets::assets()).run(move |cx: &mut App| {
        en_app::init(cx);
        en_app::bind_keys(cx);
        if let Some(file) = args.timing.clone() {
            return en_app::timing::run(file, cx);
        }
        // Window creation runs from a task, never inside the startup frame.
        cx.spawn(async move |cx| {
            cx.update(|cx| {
                let options = WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1200.), px(800.)), cx))),
                    window_min_size: Some(size(px(760.), px(480.))),
                    titlebar: Some(TitlebarOptions { title: Some("Org Mode Zero".into()), ..gpui_kit::component::TitleBar::title_bar_options() }),
                    window_decorations: Some(WindowDecorations::Client),
                    app_owns_titlebar_drag: true,
                    app_id: Some(en_app::APP_ID.into()),
                    ..Default::default()
                };
                let (win, ws) = gpui_kit::open_window(options, cx, |window, cx| en_app::Workspace::build(args, window, cx))
                    .expect("failed to open window");
                en_app::quick_window::install_os(&ws, cx);
                if let Some(steps) = demo_steps {
                    en_app::demo::start(win, ws, steps, cx);
                }
            });
        })
        .detach();
    });
}
