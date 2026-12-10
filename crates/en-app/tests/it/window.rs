use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn opens_a_window(cx: &mut TestAppContext) {
    cx.update(en_app::init);
    cx.update(|cx| {
        gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| en_app::EmptyRoot)
        })
        .expect("open window");
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}
