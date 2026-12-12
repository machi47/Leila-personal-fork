"""Switch the running Radeon GPU Profiler to a pane with one click (cursor put back where it
was) and dump the pane's text. usage: python -E -P rgp_pane3.py OUT_PREFIX "Pane" ["Pane" ...]"""
import sys, time, re, ctypes
from ctypes import wintypes
from pywinauto import Application
app = Application(backend='uia').connect(path='RadeonGPUProfiler.exe', timeout=20)
prefix = sys.argv[1]
u32 = ctypes.windll.user32
for name in sys.argv[2:]:
    win = app.top_window()
    item = [c for c in win.descendants(control_type='ListItem') if c.window_text() == name][0]
    p = wintypes.POINT(); u32.GetCursorPos(ctypes.byref(p))
    item.click_input()
    u32.SetCursorPos(p.x, p.y)
    time.sleep(8)
    win = app.top_window()
    rows = []
    for c in win.descendants():
        try:
            t = c.window_text()
            if t:
                rows.append(f'{c.element_info.control_type}\t{t}')
        except Exception:
            pass
    safe = re.sub(r'[^a-z0-9]+', '-', name.lower()).strip('-')
    open(f'{prefix}-{safe}.txt', 'w', encoding='utf-8', newline='\n').write('\n'.join(rows) + '\n')
    print(name, len(rows))
