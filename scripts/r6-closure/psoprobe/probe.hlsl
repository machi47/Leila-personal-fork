RWByteAddressBuffer o : register(u0);
[RootSignature("UAV(u0)")]
[numthreads(64, 1, 1)]
void main(uint i : SV_DispatchThreadID) { o.Store(i * 4, i * 0x01234567u + 0x89ABCDEFu); }
