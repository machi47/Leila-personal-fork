"""Whole-frame translation census: every metered pipeline (compute, pixel, vertex/mesh), the driver's real ISA.

usage: frame_census.py METER_STDERR SHADER_SAVE_DIR CAPTURE.rgp [stage=pixel|compute|mesh|vertex] [top=40]

Joins four sources by identity, none by name:
  card meter pipeline lines (LEILA_CARD_METER_PIPELINES=1, LEILA_CARD_METER_PROGRAMS=3000): ms a frame + console hashes;
  LEILA_SHADER_SAVE dump of the same run: <hash>.<stage>.cdxil (console) and .dxil (translation);
  the translation's DXIL container digest: its second half (container bytes 12..20, little-endian) is one of the two
  msgpack uint64 of the stage's .api_shader_hash in the RGP capture's CodeObject ELF (PAL metadata) (n151; on n015
  both halves matched);
  llvm-objdump (Rust toolchain, amdgcn target) over that ELF, the stage's hardware function (_amdgpu_{ps,gs,cs}_main);
  isa_dump over the console container.
Prints per-pipeline console/translated instruction counts and the time-weighted extra instructions per console
instruction by mnemonic (same weighting as mix_delta.py: each pipeline weighs its ms / its console instructions).
"""
import collections, glob, os, re, struct, subprocess, sys, tempfile

OBJDUMP = glob.glob(os.path.expanduser(r'~\.rustup\toolchains\stable-*\lib\rustlib\*\bin\llvm-objdump.exe'))[0]
ISA_DUMP = r'D:\Dev\leila-target-r6\release\examples\isa_dump.exe'
HW = {'pixel': 'ps', 'compute': 'cs', 'mesh': 'gs', 'vertex': 'gs'}

meter, dump, rgp = sys.argv[1:4]
want = sys.argv[4] if len(sys.argv) > 4 else 'pixel'
top = int(sys.argv[5]) if len(sys.argv) > 5 else 40

# 1. meter: last pipeline report
text = open(meter, encoding='utf-8', errors='replace').read().splitlines()
last = max(i for i, l in enumerate(text) if 'card pipelines over' in l)
rows = []
for l in text[last + 1:]:
    m = re.search(r'card pipeline\s+([\d.]+) ms a frame,.*draws/dispatches a frame: (.*?) \[(.*)\]\s*$', l)
    if not m:
        if rows and 'card pipeline ' not in l:
            break
        continue
    stages = dict((k, h) for k, h in re.findall(r'(\w+) ([0-9a-f]{16})', m.group(3)))
    rows.append((float(m.group(1)), m.group(2), stages))
frame_ms = sum(r[0] for r in rows)

# 2. translation digests
digest = {}
for p in glob.glob(os.path.join(dump, '*.dxil')):
    b = open(p, 'rb').read(20)
    if b[:4] == b'DXBC':
        digest[b[12:20]] = os.path.basename(p)

# 3. code objects: api hash -> (elf bytes index)
f = open(rgp, 'rb')
_, _, _, dir_off, dir_size = struct.unpack('<8sIIQQ', f.read(32))
f.seek(dir_off); d = f.read(dir_size)
work = tempfile.mkdtemp(prefix='fcensus')
owner = {}
for i in range(0, len(d) - 63, 64):
    e = d[i:i + 64]
    if e[:16].split(b'\0')[0] != b'CodeObject':
        continue
    ho, hs, do, ds = struct.unpack('<qqqq', e[24:56])
    f.seek(ho); h = f.read(hs); f.seek(do); b = f.read(ds)
    path = os.path.join(work, h[8:24].hex() + '.elf')
    open(path, 'wb').write(b)
    for m in re.finditer(rb'\xcf(.{8})\xcf(.{8})', b, re.S):
        for g in (1, 2):
            k = struct.pack('<Q', struct.unpack('>Q', m.group(g))[0])
            if k in digest:
                owner.setdefault(digest[k], path)


def mnemonics(lines):
    c = collections.Counter()
    for l in lines:
        m = re.match(r'\s*([sv]_\w+|buffer_\w+|image_\w+|global_\w+|ds_\w+|flat_\w+|scratch_\w+|exp\w*)\b', l)
        if m:
            c[re.sub(r'_e(32|64)$', '', m.group(1))] += 1
    return c


def translated(elf, hw):
    out = subprocess.run([OBJDUMP, '-d', '--mcpu=gfx1100', elf], capture_output=True, text=True).stdout
    body, on = [], False
    for l in out.splitlines():
        if re.match(r'^[0-9a-f]+ <', l):
            on = ('_amdgpu_%s_main' % hw) in l
            continue
        if on:
            body.append(re.sub(r'^\s*[0-9a-f]+:\s+(?:[0-9a-f]{8}\s+)+', ' ', l.split('//')[0]))
    return mnemonics(body)


def original(h, stage):
    t = subprocess.run([ISA_DUMP, os.path.join(dump, '%s.%s.cdxil' % (h, stage))], capture_output=True, text=True).stdout
    return mnemonics(re.sub(r'^\s*[0-9a-f]+:\s*', ' ', l) for l in t.splitlines())


# 4. join
covered = 0.0
extra = collections.Counter(); weight_total = 0.0
listing = []
for ms, name, stages in sorted(rows, key=lambda r: -r[0]):
    h = stages.get(want)
    if not h:
        continue
    key = '%s.%s.dxil' % (h, want)
    elf = owner.get(key)
    if not elf:
        continue
    pc, con = translated(elf, HW[want]), original(h, want)
    n_pc, n_con = sum(pc.values()), sum(con.values())
    if not n_con or not n_pc:
        continue
    covered += ms
    w = ms / n_con
    weight_total += ms
    for k in set(pc) | set(con):
        extra[k] += w * (pc[k] - con[k])
    if len(listing) < top:
        listing.append('%6.2f ms %-44s %s  console %5d  translated %5d  x%.2f  legacy %d cnd %d->%d' % (
            ms, name[:44], h, n_con, n_pc, n_pc / n_con, con['v_mul_legacy_f32'], con['v_cndmask_b32'],
            pc['v_cndmask_b32'] + pc['v_dual_cndmask_b32']))

stage_ms = sum(ms for ms, _, s in rows if want in s)
print('meter: %d pipelines, %.2f ms a frame; with a %s stage %.2f ms; joined to captured ISA %.2f ms (%d code objects matched)' % (
    len(rows), frame_ms, want, stage_ms, covered, len(owner)))
print('\n'.join(listing))
print('time-weighted extra instructions per console instruction (%s stage):' % want)
print('total %.3f' % (sum(extra.values()) / weight_total if weight_total else 0))
for k, v in extra.most_common(25):
    print(' %+.3f %s' % (v / weight_total, k))
print('...most reduced:')
for k, v in sorted(extra.items(), key=lambda kv: kv[1])[:8]:
    print(' %+.3f %s' % (v / weight_total, k))
