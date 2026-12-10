//! The motion event contract (plan 8, Task 2). The type is defined once in `en-editor`; this file
//! only re-exports it and routes it. Offsets are only used to find a row: a stale offset finds none
//! and the effect is dropped.
pub use en_editor::motion::MotionEvent;
use gpui_kit::*;

/// What the surfaces do with an event. Each surface task fills its arm; unknown and stale events
/// are ignored (the `_` arm).
pub fn dispatch(ev: &MotionEvent, _cx: &mut App) {
    match ev {
        // Task 5 (checkbox, TODO), 6 (reveal), 7 (capture), 8 (moves), 9 (agenda, table) add arms.
        _ => {}
    }
}

/// Delivers `e`'s events to `sink`, in emit order.
pub fn subscribe_with<T: EventEmitter<MotionEvent> + 'static>(
    e: &Entity<T>,
    cx: &mut App,
    sink: impl Fn(&MotionEvent, &mut App) + 'static,
) -> Subscription {
    cx.subscribe(e, move |_, ev: &MotionEvent, cx| sink(ev, cx))
}

/// The workspace's one subscriber: `e`'s events go to [`dispatch`].
pub fn subscribe<T: EventEmitter<MotionEvent> + 'static>(e: &Entity<T>, cx: &mut App) -> Subscription {
    subscribe_with(e, cx, dispatch)
}
