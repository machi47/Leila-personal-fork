"""Select a pane in the running Radeon GPU Profiler window and dump its text. usage: rgp_pane.py "Pane name" OUT.txt"""
import sys, time
from pywinauto import Application
app = Application(backend='uia').connect(path='RadeonGPUProfiler.exe', timeout=20)
win = app.top_window()
for b in win.descendants(control_type='Button'):
    if b.window_text() == 'OK':
        b.click_input(); time.sleep(2); break
win = app.top_window()
for c in win.descendants(control_type='ListItem'):
    if c.window_text() == sys.argv[1]:
        c.click_input()
        break
time.sleep(8)
with open(sys.argv[2], 'w', encoding='utf-8') as out:
    for c in win.descendants():
        try:
            t = c.window_text()
            if t:
                out.write(f'{c.element_info.control_type}\t{t}\n')
        except Exception:
            pass
print('ok')
