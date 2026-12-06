# Takes screenshots of the mock UI in an offscreen WebKitGTK view: snap.py OUT_DIR TAB... (env URL, PRE=js file run after load).
import sys, gi
gi.require_version('Gtk', '3.0'); gi.require_version('WebKit2', '4.1')
from gi.repository import Gtk, WebKit2, GLib
out, tabs = sys.argv[1], sys.argv[2:]
import os
if os.environ.get('REALWIN'):
    win = Gtk.Window(); win.set_default_size(1280, 800); win.move(-4000, -4000)
else:
    win = Gtk.OffscreenWindow(); win.set_default_size(1280, 800)

wv = WebKit2.WebView(); wv.get_settings().set_enable_webgl(True); win.add(wv); win.show_all()
PRE = os.environ.get('PRE', '')
queue = list(tabs)
def snap_then(name, nxt):
    def done(src, res):
        surf = wv.get_snapshot_finish(res); surf.write_to_png(f"{out}/{name}.png"); print('saved', name, flush=True); nxt()
    wv.get_snapshot(WebKit2.SnapshotRegion.VISIBLE, WebKit2.SnapshotOptions.NONE, None, done)
def step():
    if not queue: Gtk.main_quit(); return
    name = queue.pop(0)
    js = f"""(() => {{ const t=[...document.querySelectorAll('[role=tab]')].find(e=>e.textContent.trim().startsWith({name!r})); if(t) t.click(); return !!t; }})()"""
    wv.evaluate_javascript(js, -1, None, None, None, None, None)
    GLib.timeout_add(2500, lambda: (snap_then(name.lower().replace(" ", "-"), step), False)[1])
def loaded(w, ev):
    if ev == WebKit2.LoadEvent.FINISHED:
        def pre():
            wv.evaluate_javascript(open(PRE).read() if PRE else '0', -1, None, None, None, None, None)
            GLib.timeout_add(2500, lambda: (step(), False)[1]); return False
        GLib.timeout_add(3000, pre)
wv.connect('load-changed', loaded)
wv.load_uri(os.environ.get('URL','http://localhost:1431/?mock'))
GLib.timeout_add(120000, Gtk.main_quit)
Gtk.main()
