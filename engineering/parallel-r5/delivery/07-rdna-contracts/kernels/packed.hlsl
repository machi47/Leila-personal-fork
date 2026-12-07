// Self-authored; all inputs/outputs are raw packed words. No title data.
ByteAddressBuffer src : register(t0);
RWByteAddressBuffer dst : register(u0);
cbuffer Params : register(b0) { uint count; uint inputOffset; uint outputOffset; uint reserved; }
uint pick(uint w,uint s,uint n) { return ((w >> (16*s)) & 65535u) ^ (n<<15); }
float16_t h(uint b) { return asfloat16((uint16_t)b); }
uint bits(float16_t v) { return (uint)asuint16(v); }
uint oldOp(uint a,uint b,uint op) {
    precise float x=f16tof32(a), y=f16tof32(b);
    precise float r=op==0?x+y:x*y;
    return f32tof16(r)&65535u;
}
uint newOp(uint a,uint b,uint op) {
    precise float16_t x=h(a), y=h(b);
    precise float16_t r=op==0?x+y:x*y;
    return bits(r);
}
void body(uint i,bool native) {
    if(i>=count) return;
    uint4 v=src.Load4(inputOffset+i*16);
    uint lowSel=v.z&3u, highSel=(v.z>>2)&3u;
    uint lowNeg=(v.z>>4)&3u, highNeg=(v.z>>6)&3u;
    uint op=v.w&1u;
    uint2 a=uint2(pick(v.x,lowSel&1u,lowNeg&1u),pick(v.x,highSel&1u,highNeg&1u));
    uint2 b=uint2(pick(v.y,lowSel>>1,lowNeg>>1),pick(v.y,highSel>>1,highNeg>>1));
    uint2 r;
    if(native) { r=uint2(newOp(a.x,b.x,op),newOp(a.y,b.y,op)); }
    else { r=uint2(oldOp(a.x,b.x,op),oldOp(a.y,b.y,op)); }
    dst.Store(outputOffset+i*4,r.x|(r.y<<16));
}
[numthreads(64,1,1)] void Native(uint3 id:SV_DispatchThreadID) { body(id.x,true); }
[numthreads(64,1,1)] void Legacy(uint3 id:SV_DispatchThreadID) { body(id.x,false); }
// Explicit per-operation rounding in chain; no FMA contraction.
[numthreads(64,1,1)] void NativeChain(uint3 id:SV_DispatchThreadID) {
    if(id.x>=count) return;
    uint4 v=src.Load4(inputOffset+id.x*16);
    precise float16_t x=h(v.x&65535u), y=h(v.y&65535u), z=h(v.z&65535u);
    precise float16_t p=x*y;
    precise float16_t r=p+z;
    dst.Store(outputOffset+id.x*4,bits(r));
}
[numthreads(64,1,1)] void LegacyChain(uint3 id:SV_DispatchThreadID) {
    if(id.x>=count) return;
    uint4 v=src.Load4(inputOffset+id.x*16);
    uint p=oldOp(v.x&65535u,v.y&65535u,1);
    dst.Store(outputOffset+id.x*4,oldOp(p,v.z&65535u,0));
}
[numthreads(64,1,1)] void RawRoundTrip(uint3 id:SV_DispatchThreadID) {
    if(id.x>=count) return;
    uint a=src.Load(inputOffset+id.x*4)&65535u;
    dst.Store(outputOffset+id.x*4,bits(h(a)));
}
