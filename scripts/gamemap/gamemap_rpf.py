"""RPF9 plaintext header fields (first 64 bytes of each archive)."""
import struct, glob, os, sys
os.chdir(sys.argv[1])
for f in sorted(glob.glob('**/*.rpf', recursive=True)):
    b = open(f, 'rb').read(64); sz = os.path.getsize(f)
    a, bb, c = struct.unpack_from('<3I', b, 4); ident, = struct.unpack_from('<Q', b, 16)
    d, e = struct.unpack_from('<2I', b, 24); h1, h2 = struct.unpack_from('<2H', b, 32)
    g, hh, k, m = struct.unpack_from('<4I', b, 36)
    print('%-40s %7.2fGB a=%6d b=%6d c=%6d a-b=%5d d=%#x e=%#x h=%d,%d g=%5d hash=%08x k=%#08x m=%#x' % (
        f.replace(os.sep, '/'), sz / 2**30, a, bb, c, a - bb, d, e, h1, h2, g, hh, k, m))
