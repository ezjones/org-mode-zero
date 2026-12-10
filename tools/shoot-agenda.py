# /// script
# requires-python = ">=3.11"
# dependencies = ["python-xlib"]
# ///
"""Screenshots of the agenda views from the Linux build, for comparing with docs/superpowers/mockups/visual-agenda.

    uv run tools/shoot-agenda.py --root DIR --out DIR [--theme doom-one-light] [--bin PATH] [--size 1440x1060]
                                 [--views day,week,month,todos] [--sidebar]

Runs en-app under X11 (WSLg/XWayland, WAYLAND_DISPLAY unset) with a fresh --data-dir in a temp folder (only the
theme is set), drives it with XTEST (a click on the window, then keys: C-c a, d/w/m, M-x org-todo-list) and grabs
the window with ImageMagick `import`. Writes <out>/<view>.png. Never point --root at ~/org: the app writes nothing
there, but use a scratch copy (tools/demo-dates.sh, or tools/mockup-day.sh).
Build first: PATH=$PWD/tools/cargo-shim:$PATH cargo build -p en-app.
"""
import argparse, json, os, subprocess, sys, tempfile, time
from pathlib import Path

from Xlib import X, XK, display
from Xlib.ext import xtest

ap = argparse.ArgumentParser()
ap.add_argument("--root", required=True)
ap.add_argument("--out", required=True)
ap.add_argument("--theme", default="doom-one-light")
ap.add_argument("--bin", default=str(Path(os.environ.get("CARGO_TARGET_DIR", Path.home() / ".cache/emacsnext/target")) / "debug/en-app"))
ap.add_argument("--size", default="1440x1060")
ap.add_argument("--views", default="day,week,month,todos")
ap.add_argument("--sidebar", action="store_true", help="keep the file sidebar (the mockups have none)")
a = ap.parse_args()

home_org = (Path.home() / "org").resolve()
if Path(a.root).resolve() == home_org or home_org in Path(a.root).resolve().parents:
    sys.exit("shoot-agenda: refusing a root inside ~/org")
out = Path(a.out)
out.mkdir(parents=True, exist_ok=True)
W, H = (int(v) for v in a.size.split("x"))

data = tempfile.mkdtemp(prefix="shoot-agenda-")
(Path(data) / "settings.json").write_text(json.dumps({"theme": a.theme}))
env = dict(os.environ, WAYLAND_DISPLAY="")
app = subprocess.Popen([a.bin, "--root", a.root, "--data-dir", data], env=env,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    d = display.Display()
    root = d.screen().root

    def find(win):
        try:
            n = win.get_wm_name()
        except Exception:
            n = None
        if n and "emacsnext" in str(n):
            return win
        for c in win.query_tree().children:
            r = find(c)
            if r:
                return r
        return None

    w = None
    for _ in range(60):
        w = find(root)
        if w:
            break
        time.sleep(1)
    if not w:
        sys.exit("shoot-agenda: no window")
    w.configure(width=W, height=H)
    d.sync()
    time.sleep(2)

    def click(x, y):
        g = w.translate_coords(root, 0, 0)
        xtest.fake_input(d, X.MotionNotify, x=-g.x + x, y=-g.y + y)
        d.sync()
        time.sleep(0.3)
        xtest.fake_input(d, X.ButtonPress, 1)
        xtest.fake_input(d, X.ButtonRelease, 1)
        d.sync()
        time.sleep(0.5)

    def key(name, mods=()):
        codes = [d.keysym_to_keycode(XK.string_to_keysym(m)) for m in mods]
        kc = d.keysym_to_keycode(XK.string_to_keysym(name))
        for c in codes:
            xtest.fake_input(d, X.KeyPress, c)
        xtest.fake_input(d, X.KeyPress, kc)
        xtest.fake_input(d, X.KeyRelease, kc)
        for c in reversed(codes):
            xtest.fake_input(d, X.KeyRelease, c)
        d.sync()
        time.sleep(0.25)

    def text(s):
        for ch in s:
            key({"-": "minus"}.get(ch, ch))

    def shot(name):
        time.sleep(2.5)
        subprocess.run(["import", "-window", hex(w.id), str(out / f"{name}.png")], check=True)
        print(out / f"{name}.png")

    if not a.sidebar:
        click(30, 21)  # the sidebar toggle, top left
    click(W // 2, H // 2)  # focus the empty editor area, so workspace keys reach the app
    key("c", ["Control_L"])
    key("a")  # agenda_default "a": the Day view
    views = a.views.split(",")
    for v in views:
        if v == "todos":
            key("x", ["Alt_L"])
            time.sleep(0.8)
            text("org-todo-list")
            time.sleep(0.5)
            key("Return")
        else:
            key(v[0])
        shot(v)
finally:
    app.kill()
