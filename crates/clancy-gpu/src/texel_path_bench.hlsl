// The kernels of `texel_path_bench.rs`, compiled by it with `-D FMT=.. -D KIND=..`.
//
// FMT: 0 R32_UINT, 1 R16G16B16A16_FLOAT, 2 R32G32B32A32_UINT, 3 R8G8B8A8_UNORM.
// KIND, reads (each thread a 4x4 neighbourhood about its pixel, clamped to the texture):
//   0 texture load through a shader resource view (image_load)
//   1 texture load through an unordered access view
//   2 four gathers of the red channel (image_gather4), FMT 0 only
//   3 buffer load, rows in order
//   4 buffer load, 8x8 blocks of texels in order, blocks row by row
//   5 no memory: 64 rounds of two dependent multiply-adds a thread (128 VALU FMAs), for counter calibration
// KIND, writes (one texel a thread):
//   10 texture store, 11 buffer store rows in order, 12 buffer store 8x8 blocks
// Descriptor heap: 0 texture SRV, 2 a small raw output buffer UAV, 3 texture UAV, 4 raw buffer UAV.

#define RS "RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=4, b0), " \
           "StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_POINT, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP)"

cbuffer C : register(b0) { uint W; uint H; uint magic; uint pad; }
SamplerState S : register(s0);

#if FMT == 0
#define TT uint
#define BYTES 4
uint red(TT v) { return v; }
TT bload(RWByteAddressBuffer b, uint a) { return b.Load(a); }
TT make(uint v) { return v; }
void bstore(RWByteAddressBuffer b, uint a, uint v) { b.Store(a, v); }
#elif FMT == 1
#define TT float4
#define BYTES 8
uint red(TT v) { return asuint(v.x + v.y + v.z + v.w); }
TT bload(RWByteAddressBuffer b, uint a) {
    uint2 r = b.Load2(a);
    return float4(f16tof32(r.x), f16tof32(r.x >> 16), f16tof32(r.y), f16tof32(r.y >> 16));
}
TT make(uint v) { return float4(v & 1023, (v >> 10) & 1023, (v >> 20) & 1023, v >> 30) * (1.0 / 1024.0); }
void bstore(RWByteAddressBuffer b, uint a, uint v) { b.Store2(a, uint2(v & 0x3bff3bff, (v >> 3) & 0x3bff3bff)); }
#elif FMT == 2
#define TT uint4
#define BYTES 16
uint red(TT v) { return v.x ^ v.y ^ v.z ^ v.w; }
TT bload(RWByteAddressBuffer b, uint a) { return b.Load4(a); }
TT make(uint v) { return uint4(v, v * 3u, v ^ 0x55555555u, v + 7u); }
void bstore(RWByteAddressBuffer b, uint a, uint v) { b.Store4(a, make(v)); }
#else
#define TT float4
#define BYTES 4
uint red(TT v) { return asuint(v.x + v.y + v.z + v.w); }
TT bload(RWByteAddressBuffer b, uint a) {
    uint r = b.Load(a);
    return float4(r & 255, (r >> 8) & 255, (r >> 16) & 255, r >> 24) * (1.0 / 255.0);
}
TT make(uint v) { return float4(v & 255, (v >> 8) & 255, (v >> 16) & 255, v >> 24) * (1.0 / 255.0); }
void bstore(RWByteAddressBuffer b, uint a, uint v) { b.Store(a, v); }
#endif

uint lin(uint x, uint y) { return (y * W + x) * BYTES; }
uint blk(uint x, uint y) { return (((y >> 3) * (W >> 3) + (x >> 3)) * 64 + ((y & 7) << 3) + (x & 7)) * BYTES; }

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
#if KIND < 10
    uint acc = 0;
#if KIND == 5
    float a = float(id.x), b = float(id.y);
    [loop] for (uint i = 0; i < 64; ++i) { a = mad(a, 1.0001, b); b = mad(b, 0.9999, a); }
    acc = asuint(a + b);
#elif KIND == 2
    Texture2D<uint> g = ResourceDescriptorHeap[0];
    float2 inv = float2(1.0 / W, 1.0 / H);
    [unroll] for (int gy = 0; gy < 2; ++gy)
    [unroll] for (int gx = 0; gx < 2; ++gx) {
        uint4 q = g.GatherRed(S, (float2(id.xy) + float2(gx * 2, gy * 2)) * inv);
        acc += q.x + q.y + q.z + q.w;
    }
#else
    [unroll] for (int dy = -1; dy <= 2; ++dy)
    [unroll] for (int dx = -1; dx <= 2; ++dx) {
        uint x = (uint)clamp((int)id.x + dx, 0, (int)W - 1);
        uint y = (uint)clamp((int)id.y + dy, 0, (int)H - 1);
#if KIND == 0
        Texture2D<TT> t = ResourceDescriptorHeap[0];
        acc += red(t.Load(int3(x, y, 0)));
#elif KIND == 1
        RWTexture2D<TT> t = ResourceDescriptorHeap[3];
        acc += red(t[uint2(x, y)]);
#elif KIND == 3
        RWByteAddressBuffer b = ResourceDescriptorHeap[4];
        acc += red(bload(b, lin(x, y)));
#else
        RWByteAddressBuffer b = ResourceDescriptorHeap[4];
        acc += red(bload(b, blk(x, y)));
#endif
    }
#endif
    RWByteAddressBuffer o = ResourceDescriptorHeap[2];
    if (acc == magic) o.Store(0, acc);
#else
    uint v = (id.x * 0x9E3779B9u) ^ (id.y * 0x85EBCA6Bu) ^ magic;
    v ^= v >> 15; v *= 0x2C1B3C6Du; v ^= v >> 12;
#if KIND == 10
    RWTexture2D<TT> t = ResourceDescriptorHeap[3];
    t[id.xy] = make(v);
#elif KIND == 11
    RWByteAddressBuffer b = ResourceDescriptorHeap[4];
    bstore(b, lin(id.x, id.y), v);
#else
    RWByteAddressBuffer b = ResourceDescriptorHeap[4];
    bstore(b, blk(id.x, id.y), v);
#endif
#endif
}
