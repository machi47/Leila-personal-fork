"""Sample the AMD card's gfx clock, memory clock, gfx activity and board power through ADL (atiadlxx.dll,
installed with the driver; no admin). usage: gpuclock.py OUT.csv [period_ms=20] [seconds=0 (forever)]
Columns: t_s, gfx_mhz, mem_mhz, gfx_activity_pct, power_w, pct52. Sensor ids are ADL_PMLOG_* (1 GFXCLK, 2 MEMCLK,
19 INFO_ACTIVITY_GFX, 73 power in W: 235-257 W under a full arithmetic load on the RX 7900 XT, 2026-12-12).
Id 52 is a percentage, not watts (17-20 idle, pinned at 100 under that load; read as power until 2026-12-12)."""
import ctypes, sys, time
from ctypes import c_int, c_void_p, POINTER, byref, Structure, CFUNCTYPE, c_char
out = sys.argv[1]; period = (int(sys.argv[2]) if len(sys.argv) > 2 else 20) / 1000.0
secs = float(sys.argv[3]) if len(sys.argv) > 3 else 0.0
adl = ctypes.WinDLL('atiadlxx.dll')
_bufs = []
MALLOC = CFUNCTYPE(c_void_p, c_int)
def _malloc(n):
    b = ctypes.create_string_buffer(n); _bufs.append(b); return ctypes.addressof(b)
malloc = MALLOC(_malloc)
ctx = c_void_p()
assert adl.ADL2_Main_Control_Create(malloc, 1, byref(ctx)) == 0, 'ADL init failed'
n = c_int(); adl.ADL2_Adapter_NumberOfAdapters_Get(ctx, byref(n))
class AdapterInfo(Structure):
    _fields_ = [('iSize', c_int), ('iAdapterIndex', c_int), ('strUDID', c_char * 256), ('iBusNumber', c_int),
                ('iDeviceNumber', c_int), ('iFunctionNumber', c_int), ('iVendorID', c_int), ('strAdapterName', c_char * 256),
                ('strDisplayName', c_char * 256), ('iPresent', c_int), ('iExist', c_int), ('strDriverPath', c_char * 256),
                ('strDriverPathExt', c_char * 256), ('strPNPString', c_char * 256), ('iOSDisplayIndex', c_int)]
infos = (AdapterInfo * n.value)()
adl.ADL2_Adapter_AdapterInfo_Get(ctx, byref(infos), ctypes.sizeof(infos))
idx = next(i.iAdapterIndex for i in infos if b'Radeon RX' in i.strAdapterName and i.iPresent)
name = next(i.strAdapterName for i in infos if i.iAdapterIndex == idx).decode(errors='replace')
class Sensor(Structure): _fields_ = [('supported', c_int), ('value', c_int)]
class PMLog(Structure): _fields_ = [('size', c_int), ('sensors', Sensor * 256)]
log = PMLog()
f = open(out, 'w', newline='')
f.write('t_s,gfx_mhz,mem_mhz,gfx_activity_pct,power_w,pct52\n')
print('adapter', idx, name, flush=True)
t0 = time.perf_counter(); nxt = t0
while True:
    log.size = ctypes.sizeof(log)
    if adl.ADL2_New_QueryPMLogData_Get(ctx, idx, byref(log)) == 0:
        s = log.sensors
        f.write('%.3f,%d,%d,%d,%d,%d\n' % (time.perf_counter() - t0, s[1].value, s[2].value, s[19].value, s[73].value, s[52].value))
    nxt += period
    if secs and nxt - t0 > secs: break
    d = nxt - time.perf_counter()
    if d > 0: time.sleep(d)
    if int(nxt - t0) % 5 == 0: f.flush()
f.close()
