# Takes screenshots of the mock UI in an offscreen WebKitGTK view (nothing shows on the screen).
#   snap.py OUT_DIR SHOT...      a SHOT is `file=Tab`, `file=Tab/Part` or `file=Tab/Part+script.js` (or just `Tab`)
# Env: SIZE (default 1280x800), URL (default the mock), PRE = a JS file run once after the page loaded (pre.js: hides the demo note, picks the
# profile). `Part` clicks a part switcher button (e.g. Tests/Scenarios); `+script.js` runs before the picture.
import sys, os, gi
gi.require_version('Gtk', '3.0'); gi.require_version('WebKit2', '4.1')
from gi.repository import Gtk, WebKit2, GLib
out, shots = sys.argv[1], sys.argv[2:]
W, H = (int(v) for v in os.environ.get('SIZE', '1280x800').split('x'))
if os.environ.get('REALWIN'):
    win = Gtk.Window(); win.set_default_size(W, H); win.move(-4000, -4000)
else:
    win = Gtk.OffscreenWindow(); win.set_default_size(W, H)

wv = WebKit2.WebView(); wv.get_settings().set_enable_webgl(True); win.add(wv); win.show_all()
PRE = os.environ.get('PRE', '')
queue = list(shots)
def js(code):
    wv.evaluate_javascript(code, -1, None, None, None, None, None)
def snap_then(name, nxt):
    # The offscreen window's own picture (a GdkPixbuf): needs no GTK–cairo bridge for Python (python3-gi-cairo).
    pix = win.get_pixbuf() if isinstance(win, Gtk.OffscreenWindow) else None
    if pix is not None:
        pix.savev(f"{out}/{name}.png", 'png', [], []); print('saved', name, flush=True); nxt(); return
    def done(src, res):
        surf = wv.get_snapshot_finish(res); surf.write_to_png(f"{out}/{name}.png"); print('saved', name, flush=True); nxt()
    wv.get_snapshot(WebKit2.SnapshotRegion.VISIBLE, WebKit2.SnapshotOptions.NONE, None, done)
def step():
    if not queue: Gtk.main_quit(); return
    spec = queue.pop(0)
    name, _, what = spec.rpartition('=') if '=' in spec else (None, '', spec)
    what, _, script = what.partition('+')
    tab, _, part = what.partition('/')
    name = name or (part or tab).lower().replace(' ', '-')
    js(f"""(() => {{ const t=[...document.querySelectorAll('[role=tab]')].find(e=>e.textContent.trim().startsWith({tab!r})); if(t) t.click(); }})()""")
    def then_part():
        if part:
            js(f"""(() => {{ const b=[...document.querySelectorAll('.parts button')].find(e=>e.textContent.trim()==={part!r}); if(b) b.click(); }})()""")
        if script:
            js(open(script).read())
        # The update notice can come after pre.js ran: "Later" before every picture.
        js("(() => { const b=[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Later'); if(b) b.click(); })()")
        GLib.timeout_add(3500, lambda: (snap_then(name, step), False)[1])
        return False
    GLib.timeout_add(1200, then_part)
def loaded(w, ev):
    if ev == WebKit2.LoadEvent.FINISHED:
        def pre():
            js(open(PRE).read() if PRE else '0')
            GLib.timeout_add(2500, lambda: (step(), False)[1]); return False
        GLib.timeout_add(3000, pre)
wv.connect('load-changed', loaded)
wv.load_uri(os.environ.get('URL', 'http://localhost:1431/?mock'))
GLib.timeout_add(180000, Gtk.main_quit)
Gtk.main()
