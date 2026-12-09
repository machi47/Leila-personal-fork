"""Runtime-neutral bench driver: the same input schedule as drive.py for any GTA VI runtime.

usage: xdrive.py RUN_DIR PID [deadline_s=2400]

Input goes through SendInput (scan codes) to the foreground window, so the runtime's window must be in
front. "Heavy rendering" (drive.py: >= 200 draws in 10 of the last 30 frames) is taken from the card itself:
the ADL gfx activity of the discrete Radeon >= 70 % in at least 8 of the last 10 one-second samples.
Phase 1: Enter (A) every 4 s until heavy. Phase 2: wait DRIVE_FIRST_SKIP_S (20) s, then hold Space (A)
3 s eight times, 12 s apart (the three skippable opening cutscenes). Every action is logged with wall time.
Writes RUN_DIR/drive.log and RUN_DIR/activity.csv (1 Hz gfx clock and activity)."""
import ctypes, ctypes.wintypes as wt, os, sys, time
from ctypes import c_int, c_void_p, byref, Structure, CFUNCTYPE, c_char

run, pid = sys.argv[1], int(sys.argv[2])
deadline_s = float(sys.argv[3]) if len(sys.argv) > 3 else 2400.0
log = open(os.path.join(run, 'drive.log'), 'a', buffering=1)
act = open(os.path.join(run, 'activity.csv'), 'a', buffering=1)
act.write('t,gfx_mhz,activity\n')


def say(msg):
    log.write('%.1f %s\n' % (time.time(), msg))


# --- ADL gfx activity
adl = ctypes.WinDLL('atiadlxx.dll')
_bufs = []
MALLOC = CFUNCTYPE(c_void_p, c_int)
malloc = MALLOC(lambda n: (_bufs.append(ctypes.create_string_buffer(n)), ctypes.addressof(_bufs[-1]))[1])
ctx = c_void_p()
adl.ADL2_Main_Control_Create(malloc, 1, byref(ctx))
n = c_int()
adl.ADL2_Adapter_NumberOfAdapters_Get(ctx, byref(n))


class AdapterInfo(Structure):
    _fields_ = [('iSize', c_int), ('iAdapterIndex', c_int), ('strUDID', c_char * 256), ('iBusNumber', c_int),
                ('iDeviceNumber', c_int), ('iFunctionNumber', c_int), ('iVendorID', c_int), ('strAdapterName', c_char * 256),
                ('strDisplayName', c_char * 256), ('iPresent', c_int), ('iExist', c_int), ('strDriverPath', c_char * 256),
                ('strDriverPathExt', c_char * 256), ('strPNPString', c_char * 256), ('iOSDisplayIndex', c_int)]


infos = (AdapterInfo * n.value)()
adl.ADL2_Adapter_AdapterInfo_Get(ctx, byref(infos), ctypes.sizeof(infos))
idx = next(i.iAdapterIndex for i in infos if b'Radeon RX' in i.strAdapterName and i.iPresent)


class Sensor(Structure):
    _fields_ = [('supported', c_int), ('value', c_int)]


class PMLog(Structure):
    _fields_ = [('size', c_int), ('sensors', Sensor * 256)]


pm = PMLog()


def sample():
    pm.size = ctypes.sizeof(pm)
    if adl.ADL2_New_QueryPMLogData_Get(ctx, idx, byref(pm)) != 0:
        return 0, 0
    return pm.sensors[1].value, pm.sensors[19].value


# --- SendInput
user32 = ctypes.WinDLL('user32', use_last_error=True)
KEYEVENTF_SCANCODE, KEYEVENTF_KEYUP = 0x0008, 0x0002
SCAN = {'Enter': 0x1C, 'Space': 0x39}


class KEYBDINPUT(Structure):
    _fields_ = [('wVk', wt.WORD), ('wScan', wt.WORD), ('dwFlags', wt.DWORD), ('time', wt.DWORD), ('dwExtraInfo', ctypes.c_size_t)]


class INPUT(Structure):
    class _U(ctypes.Union):
        _fields_ = [('ki', KEYBDINPUT), ('pad', ctypes.c_byte * 32)]
    _anonymous_ = ('u',)
    _fields_ = [('type', wt.DWORD), ('u', _U)]


def key(name, up):
    i = INPUT(type=1)
    i.ki = KEYBDINPUT(0, SCAN[name], KEYEVENTF_SCANCODE | (KEYEVENTF_KEYUP if up else 0), 0, 0)
    user32.SendInput(1, byref(i), ctypes.sizeof(i))


def foreground_pid():
    h = user32.GetForegroundWindow()
    p = wt.DWORD()
    user32.GetWindowThreadProcessId(h, byref(p))
    return p.value


def alive():
    k = ctypes.WinDLL('kernel32')
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return False
    code = wt.DWORD()
    k.GetExitCodeProcess(h, byref(code))
    k.CloseHandle(h)
    return code.value == 259


history = []


def tick():
    mhz, a = sample()
    history.append(a)
    act.write('%.1f,%d,%d\n' % (time.time(), mhz, a))


def press(name, hold):
    fg = foreground_pid()
    key(name, False)
    end = time.time() + hold
    while time.time() < end:
        time.sleep(0.05)
    key(name, True)
    say('press %s %.2f%s' % (name, hold, '' if fg == pid else ' (foreground is pid %d, not the runtime)' % fg))


def wait(seconds):
    end = time.time() + seconds
    while time.time() < end:
        tick()
        time.sleep(1.0)


def heavy():
    return len(history) >= 10 and sum(a >= 70 for a in history[-10:]) >= 8


start = time.time()
say('driving pid %d' % pid)
while time.time() < start + deadline_s and alive() and not heavy():
    press('Enter', 0.25)
    wait(4)
say('heavy rendering seen' if heavy() else 'gave up waiting for heavy rendering')
wait(float(os.environ.get('DRIVE_FIRST_SKIP_S', '20')))
for _ in range(8):
    press('Space', 3.0)
    wait(12)
say('input finished')
while alive():
    wait(5)
say('runtime ended')
