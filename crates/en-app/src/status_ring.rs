//! A TODO chip's ring and a word goal's ring: geometry as pure functions, drawing as one canvas.
use gpui_kit::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RingFill {
    /// An outline only.
    Empty,
    /// A full disc with a tick.
    Full,
}

/// A done keyword is a full disc, any other an empty ring.
pub fn ring_fill(done: bool) -> RingFill {
    if done {
        RingFill::Full
    } else {
        RingFill::Empty
    }
}

/// A check mark inside a ring of radius `r`: three points.
pub fn tick_points(cx: f32, cy: f32, r: f32) -> [(f32, f32); 3] {
    [(cx - 0.45 * r, cy + 0.02 * r), (cx - 0.1 * r, cy + 0.38 * r), (cx + 0.5 * r, cy - 0.35 * r)]
}

fn pt(p: (f32, f32)) -> Point<Pixels> {
    point(px(p.0), px(p.1))
}

/// A ring of `size` px in `color`; a done one is filled and ticked in `bg`.
pub fn ring(done: bool, size: f32, color: Hsla, bg: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (ox, oy): (f32, f32) = (b.origin.x.into(), b.origin.y.into());
            let (cx, cy) = (ox + size / 2., oy + size / 2.);
            let stroke = (size / 8.).max(1.);
            let r = size / 2. - stroke / 2.;
            let sq = |d: f32| Size { width: px(d), height: px(d) };
            match ring_fill(done) {
                RingFill::Empty => {
                    window.paint_quad(
                        outline(Bounds::new(point(px(ox + stroke / 2.), px(oy + stroke / 2.)), sq(size - stroke)), color, BorderStyle::Solid)
                            .corner_radii(px(size / 2.)),
                    );
                }
                RingFill::Full => {
                    window.paint_quad(fill(Bounds::new(point(px(ox), px(oy)), sq(size)), color).corner_radii(px(size / 2.)));
                    let t = tick_points(cx, cy, r);
                    let mut pb = PathBuilder::stroke(px((size / 9.).max(1.)));
                    pb.move_to(pt(t[0]));
                    pb.line_to(pt(t[1]));
                    pb.line_to(pt(t[2]));
                    if let Ok(p) = pb.build() {
                        window.paint_path(p, bg);
                    }
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
}

/// The points along the first `fraction` of a circle of radius `r`, clockwise from the top.
pub fn arc_points(cx: f32, cy: f32, r: f32, fraction: f32) -> Vec<(f32, f32)> {
    let sweep = fraction.clamp(0., 1.) * std::f32::consts::TAU;
    let steps = (fraction.clamp(0., 1.) * 48.).ceil() as usize;
    if steps == 0 {
        return Vec::new();
    }
    (0..=steps)
        .map(|i| {
            let a = sweep * i as f32 / steps as f32;
            (cx + r * a.sin(), cy - r * a.cos())
        })
        .collect()
}

/// A goal's ring of `size` px: a `track` outline with an arc of `fraction` in `color`; a `complete` one is the
/// done ring. Static.
pub fn progress_ring(fraction: f32, complete: bool, size: f32, color: Hsla, track: Hsla, bg: Hsla) -> AnyElement {
    if complete {
        return ring(true, size, color, bg).into_any_element();
    }
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (ox, oy): (f32, f32) = (b.origin.x.into(), b.origin.y.into());
            let stroke = (size / 6.).max(1.);
            let r = size / 2. - stroke / 2.;
            let side = Size { width: px(size - stroke), height: px(size - stroke) };
            window.paint_quad(
                outline(Bounds::new(point(px(ox + stroke / 2.), px(oy + stroke / 2.)), side), track, BorderStyle::Solid)
                    .corner_radii(px(size / 2.)),
            );
            let mut points = arc_points(ox + size / 2., oy + size / 2., r, fraction).into_iter();
            let Some(first) = points.next() else { return };
            let mut pb = PathBuilder::stroke(px(stroke));
            pb.move_to(pt(first));
            for p in points {
                pb.line_to(pt(p));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}
