"""A GTK 3 window with everything darktable uses: menus, lists, dialogs, text fields, pen, pinch, dragging. Prints what arrives."""
import gi, sys
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, Gdk, GLib
def say(*a): print('GOT', *a, flush=True)
w = Gtk.Window(title='probe'); w.set_default_size(900, 600); w.connect('destroy', Gtk.main_quit)
w.connect('configure-event', lambda w, e: say('size', e.width, e.height, 'scale', w.get_scale_factor()) and False)
grid = Gtk.Box(orientation=Gtk.Orientation.VERTICAL); w.add(grid)
bar = Gtk.MenuBar(); item = Gtk.MenuItem(label='Menu'); sub = Gtk.Menu(); item.set_submenu(sub); bar.append(item)
for n in ('one', 'two', 'three'): m = Gtk.MenuItem(label=n); m.connect('activate', lambda m, n=n: say('menu', n)); sub.append(m)
deep = Gtk.MenuItem(label='deeper'); dm = Gtk.Menu(); deep.set_submenu(dm); dm.append(Gtk.MenuItem(label='inside')); sub.append(deep)
grid.pack_start(bar, False, False, 0)
row = Gtk.Box(spacing=8); grid.pack_start(row, False, False, 4)
combo = Gtk.ComboBoxText(); [combo.append_text(f'choice {i}') for i in range(12)]; combo.set_active(0); combo.connect('changed', lambda c: say('combo', c.get_active_text())); row.pack_start(combo, False, False, 4)
entry = Gtk.Entry(); entry.connect('changed', lambda e: say('entry', repr(e.get_text()))); row.pack_start(entry, False, False, 4)
spin = Gtk.SpinButton.new_with_range(0, 100, 1); spin.set_input_purpose(Gtk.InputPurpose.DIGITS); spin.connect('value-changed', lambda s: say('spin', s.get_value())); row.pack_start(spin, False, False, 4)
scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1); scale.set_size_request(250, -1); scale.connect('value-changed', lambda s: say('scale', s.get_value())); row.pack_start(scale, False, False, 4)
def dialog(b):
    d = Gtk.Dialog(title='A dialog', transient_for=w, modal=True); d.add_buttons('Cancel', 0, 'OK', 1); d.set_default_size(420, 240); d.get_content_area().add(Gtk.Label(label='Question?')); e = Gtk.Entry(); d.get_content_area().pack_end(e, False, False, 8)
    d.connect('response', lambda d, r: (say('dialog', r), d.destroy())); d.show_all()
b = Gtk.Button(label='Dialog'); b.connect('clicked', dialog); row.pack_start(b, False, False, 4)
pb = Gtk.MenuButton(label='Popover'); po = Gtk.Popover(); po.add(Gtk.Label(label='inside a popover', margin=30)); po.get_child().show(); pb.set_popover(po); row.pack_start(pb, False, False, 4)
def copy(b): Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text('copied in GTK', -1)
c = Gtk.Button(label='Copy'); c.connect('clicked', copy); row.pack_start(c, False, False, 4)
def paste(b): Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).request_text(lambda c, t: say('paste', repr(t)))
v = Gtk.Button(label='Paste'); v.connect('clicked', paste); row.pack_start(v, False, False, 4)
area = Gtk.DrawingArea(); area.set_vexpand(True); area.add_events(Gdk.EventMask.ALL_EVENTS_MASK); grid.pack_start(area, True, True, 0); pts = []
def draw(a, cr):
    cr.set_source_rgb(.15, .3, .35); cr.paint(); cr.set_source_rgb(1, .8, .2)
    for x, y, p in pts: cr.arc(x, y, 1 + p * 14, 0, 7); cr.fill()
area.connect('draw', draw); stat = {}
def ev(a, e):
    t = e.type; dev = e.get_source_device(); src = dev.get_source().value_nick if dev else '?'
    if t == Gdk.EventType.MOTION_NOTIFY and src in ('pen', 'eraser'):
        ok, p = e.get_axis(Gdk.AxisUse.PRESSURE); ok2, tx = e.get_axis(Gdk.AxisUse.XTILT); pts.append((e.x, e.y, p)); a.queue_draw_area(int(e.x) - 20, int(e.y) - 20, 40, 40)
        stat['pen'] = stat.get('pen', 0) + 1; stat['last'] = f'p={p:.2f} tilt={tx:.2f}'
    elif t == Gdk.EventType.BUTTON_PRESS:
        say('press', e.get_button()[1], src, int(e.x), int(e.y))
        if e.get_button()[1] == 3: m = Gtk.Menu(); i = Gtk.MenuItem(label='context entry'); i.connect('activate', lambda i: say('context')); m.append(i); m.show_all(); m.popup_at_pointer(e); a.menu = m
    elif t == Gdk.EventType.BUTTON_RELEASE: say('release', e.get_button()[1], src, stat); stat.clear()
    elif t == Gdk.EventType.SCROLL: say('scroll', e.direction.value_nick, e.get_scroll_deltas())
    elif t in (Gdk.EventType.TOUCH_BEGIN, Gdk.EventType.TOUCH_END, Gdk.EventType.TOUCH_CANCEL): say(t.value_nick)
    return False
area.connect('event', ev)
z = Gtk.GestureZoom.new(area); z.connect('scale-changed', lambda g, s: stat.__setitem__('zoom', s)); z.connect('end', lambda g, s: say('zoom', round(stat.pop('zoom', 0), 2))); w.z = z
w.connect('key-press-event', lambda w, e: say('key', Gdk.keyval_name(e.keyval), 'state', int(e.state)) and False)
w.show_all(); sub.show_all(); Gtk.main()
