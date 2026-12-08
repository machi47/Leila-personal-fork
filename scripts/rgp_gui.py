"""Open an RGP capture in Radeon GPU Profiler and dump the text of its panes (UI Automation)."""
import sys, time, subprocess
from pywinauto import Desktop, Application
RGP = r'D:\Dev\tools\rdts\RadeonDeveloperToolSuite-2026-10-02-1872\RadeonGPUProfiler.exe'
path = sys.argv[1]
out = open(sys.argv[2], 'w', encoding='utf-8')
app = Application(backend='uia').start(f'"{RGP}" "{path}"', timeout=60)
deadline = time.time() + 600
win = None
while time.time() < deadline:
    try:
        win = app.top_window()
        texts = [c.window_text() for c in win.descendants() if c.window_text()]
        if any('Frame summary' in t or 'frame summary' in t.lower() for t in texts) or any('Barriers' == t for t in texts):
            break
    except Exception as e:
        pass
    time.sleep(5)
time.sleep(10)
for c in win.descendants():
    try:
        t = c.window_text()
        if t:
            out.write(f'{c.element_info.control_type}\t{t}\n')
    except Exception:
        pass
out.close()
print('done')
