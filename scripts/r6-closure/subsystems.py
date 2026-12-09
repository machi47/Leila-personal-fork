"""Title programs grouped into rendering subsystems by their debug names (first matching rule wins), for one or two
runs' LEILA_CARD_METER_PIPELINES reports. usage: subsystems.py RUN_A [RUN_B] [--from-s 165] [--show NAME]"""
import re, sys, os, importlib.util
here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location('p', os.path.join(here, 'pipes_by_program.py'))
RULES = [
    ('shadows', r'Shadow|Cascade|ShadowMask'),
    ('GI: screen probes / final gather', r'ScreenProbe|FinalGather|Gather_Classified|BentCone|ReconstructRaymarch|ReconstructSurfaces|ActivateRays|Raymarch|Radiance|Disocclusion|Probe'),
    ('lighting: tiled material resolve', r'^TL_|MaterialTiles|MaterialMasks|ApplyCombinedDeferred|DeferredLight|Lighting|LightCull|Classif'),
    ('temporal / upscale', r'Temporal|TAA|FSR|Upscal|Reproject|History'),
    ('volumetrics / sky / atmosphere', r'Volum|Fog|Cloud|Sky|Atmos|Scatter'),
    ('water', r'Water|Ocean|River|Caustic'),
    ('post / composite', r'Blur|Bloom|Tonemap|Exposure|LUT|DOF|MotionBlur|Composite(?!Indirect)|Blit|Lens|Grain|Sharpen'),
    ('visibility / culling', r'Cull|Occlu|HiZ|Hiz|Depth.*Pyramid|ReZ|InitArgs|Visib|Compact|Batch'),
    ('hair / strands', r'Strand|Hair'),
    ('particles / VFX', r'Particle|Ptfx|Vfx|Smoke|Fire|Spark'),
    ('decals / blend', r'Decal|IndirectDrawBlend|Blend'),
    ('G-buffer geometry', r'Deferred|Textured|GBuffer|Foliage|Ped|Vehicle|Octa|Prepass|MS_|VS_|Terrain|Tree|Grass|draw_screen_space'),
    ('UI', r'Cxform|Scaleform|Font|UI_'),
]
def group(name):
    for g, rx in RULES:
        if re.search(rx, name, re.I): return g
    return 'other'
if __name__ == '__main__':
    argv = sys.argv[1:]
    opt = {argv[i]: argv[i + 1] for i in range(len(argv) - 1) if argv[i].startswith('--')}
    runs = [a for i, a in enumerate(argv) if not a.startswith('--') and not (i > 0 and argv[i - 1].startswith('--'))]
    sys.argv = [sys.argv[0]] + runs + ['--from-s', opt.get('--from-s', '165'), '--top', '0']
    p = importlib.util.module_from_spec(spec)
    import io, contextlib
    with contextlib.redirect_stdout(io.StringIO()): spec.loader.exec_module(p)
    loaded = [p.load(r) for r in runs]
    tables = []
    for total, rows, n in loaded:
        t = {}
        for k, (ms, c) in rows.items():
            e = t.setdefault(group(k), [0.0, 0.0, 0]); e[0] += ms; e[1] += c; e[2] += 1
        tables.append((total, t))
    keys = sorted(set().union(*[set(t) for _, t in tables]), key=lambda g: -tables[0][1].get(g, [0])[0])
    hdr = '%-36s' % 'subsystem' + ''.join('%10s %7s' % (os.path.basename(r)[:10], 'n') for r in runs) + ('   x' if len(runs) > 1 else '')
    print(hdr)
    for g in keys:
        cells = [t.get(g, [0, 0, 0]) for _, t in tables]
        line = '%-36s' % g + ''.join('%10.2f %7d' % (c[0], c[2]) for c in cells)
        if len(cells) > 1 and cells[1][0] > 0.05: line += '  %4.2f' % (cells[0][0] / cells[1][0])
        print(line)
    for (total, t), r in zip(tables, runs):
        named = sum(e[0] for e in t.values())
        print('%s: %.2f ms in the named programs of %.2f ms timed (%.0f%%)' % (os.path.basename(r), named, total, 100 * named / total))
    if '--show' in opt:
        for k, (ms, c) in sorted(loaded[0][1].items(), key=lambda x: -x[1][0]):
            if group(k) == opt['--show']: print('  %6.2f %s' % (ms, k))
