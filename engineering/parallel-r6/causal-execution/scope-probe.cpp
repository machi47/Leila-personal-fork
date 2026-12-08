// Native D3D12 scope-cost and fence-handoff experiment. No title data.
// C++17, MSVC, Windows SDK. Dedicated RX 7900 XT only.
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <d3d12sdklayers.h>
#include <dxgi1_6.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <iomanip>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>
#include <vector>
using Microsoft::WRL::ComPtr;
using Clock=std::chrono::steady_clock;
using u32=uint32_t;
using u64=uint64_t;
static double us(Clock::time_point a,Clock::time_point b){return std::chrono::duration<double,std::micro>(b-a).count();}
static void ok(HRESULT h,const char* where){
 if(FAILED(h)){std::cerr<<where<<" HRESULT 0x"<<std::hex<<static_cast<unsigned>(h)<<std::dec<<"\n";throw std::runtime_error(where);}
}
static void require(bool b,const char* why){if(!b)throw std::runtime_error(why);}
struct Event {
 HANDLE h=CreateEventW(nullptr,FALSE,FALSE,nullptr);
 Event(){require(h!=nullptr,"CreateEventW failed");}
 ~Event(){CloseHandle(h);}
 Event(const Event&)=delete;
 Event& operator=(const Event&)=delete;
};
struct Queue {
 ComPtr<ID3D12CommandQueue> q;
 ComPtr<ID3D12Fence> fence;
 u64 next=0;
 Event event;
 void init(ID3D12Device* d,D3D12_COMMAND_LIST_TYPE type){
  D3D12_COMMAND_QUEUE_DESC desc{};desc.Type=type;
  ok(d->CreateCommandQueue(&desc,IID_PPV_ARGS(&q)),"CreateCommandQueue");
  ok(d->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)),"CreateFence");
 }
 u64 signal(){require(next<std::numeric_limits<u64>::max()-1,"fence overflow");++next;ok(q->Signal(fence.Get(),next),"Queue Signal");return next;}
 void wait(u64 v){
  auto current=fence->GetCompletedValue();
  require(current!=std::numeric_limits<u64>::max(),"device removed");
  if(current<v){
   ok(fence->SetEventOnCompletion(v,event.h),"SetEventOnCompletion");
   require(WaitForSingleObject(event.h,30000)==WAIT_OBJECT_0,"GPU wait timed out or failed");
  }
  current=fence->GetCompletedValue();
  require(current!=std::numeric_limits<u64>::max()&&current>=v,"invalid fence completion");
 }
 void execute(ID3D12CommandList* list){q->ExecuteCommandLists(1,&list);}
};
struct List {
 ComPtr<ID3D12CommandAllocator> allocator;
 ComPtr<ID3D12GraphicsCommandList> cmd;
 List(ID3D12Device* d,D3D12_COMMAND_LIST_TYPE t){
  ok(d->CreateCommandAllocator(t,IID_PPV_ARGS(&allocator)),"CreateCommandAllocator");
  ok(d->CreateCommandList(0,t,allocator.Get(),nullptr,IID_PPV_ARGS(&cmd)),"CreateCommandList");
 }
 void close(){ok(cmd->Close(),"Close command list");}
};
static ComPtr<ID3D12Resource> buffer(ID3D12Device* d,u64 bytes,D3D12_HEAP_TYPE type,D3D12_RESOURCE_STATES state,D3D12_RESOURCE_FLAGS flags=D3D12_RESOURCE_FLAG_NONE){
 D3D12_HEAP_PROPERTIES hp{};hp.Type=type;hp.CreationNodeMask=1;hp.VisibleNodeMask=1;
 D3D12_RESOURCE_DESC rd{};rd.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;rd.Width=bytes;rd.Height=1;rd.DepthOrArraySize=1;rd.MipLevels=1;rd.Format=DXGI_FORMAT_UNKNOWN;rd.SampleDesc.Count=1;rd.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;rd.Flags=flags;
 ComPtr<ID3D12Resource> r;ok(d->CreateCommittedResource(&hp,D3D12_HEAP_FLAG_NONE,&rd,state,nullptr,IID_PPV_ARGS(&r)),"CreateCommittedResource");return r;
}
static D3D12_RESOURCE_BARRIER transition(ID3D12Resource* r,D3D12_RESOURCE_STATES from,D3D12_RESOURCE_STATES to){
 D3D12_RESOURCE_BARRIER b{};b.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;b.Transition.pResource=r;b.Transition.Subresource=D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;b.Transition.StateBefore=from;b.Transition.StateAfter=to;return b;
}
static constexpr u32 WORDS=1024;
static constexpr u64 BYTES=WORDS*sizeof(u32);
static const char HLSL[]=R"hlsl(
RWStructuredBuffer<uint> dst : register(u0);
cbuffer Args : register(b0) { uint seed; uint rounds; };
[numthreads(64,1,1)]
void main(uint3 id:SV_DispatchThreadID) {
 uint x=seed ^ (id.x*0x9e3779b9u);
 for(uint i=0;i<rounds;i++){ x=x*1664525u+1013904223u; x^=x>>13; }
 dst[id.x]=x;
}
)hlsl";
static u32 expected(u32 seed,u32 rounds,u32 i){
 u32 x=seed^(i*0x9e3779b9u);
 for(u32 j=0;j<rounds;j++){x=x*1664525u+1013904223u;x^=x>>13;}
 return x;
}
static u32 seedFor(u32 repetition,u32 list){return 0xcafe0021u^(repetition*0x9e3779b9u)^(list*0x85ebca6bu);}
struct Harness {
 ComPtr<IDXGIAdapter1> adapter;
 ComPtr<ID3D12Device> device;
 ComPtr<ID3D12RootSignature> root;
 ComPtr<ID3D12PipelineState> pso;
 ComPtr<ID3D12InfoQueue> info;
 Queue direct,copy;
 u64 frequency=0;
 explicit Harness(bool debug){
  if(debug){ComPtr<ID3D12Debug> dbg;ok(D3D12GetDebugInterface(IID_PPV_ARGS(&dbg)),"D3D12 debug interface");dbg->EnableDebugLayer();}
  ComPtr<IDXGIFactory6> factory;ok(CreateDXGIFactory2(0,IID_PPV_ARGS(&factory)),"CreateDXGIFactory2");
  for(UINT i=0;;i++){
   ComPtr<IDXGIAdapter1> a;auto hr=factory->EnumAdapters1(i,&a);if(hr==DXGI_ERROR_NOT_FOUND)break;ok(hr,"EnumAdapters1");
   DXGI_ADAPTER_DESC1 desc{};ok(a->GetDesc1(&desc),"GetDesc1");
   const std::wstring name(desc.Description);
   if(desc.VendorId!=0x1002||(desc.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)||name.find(L"7900 XT")==std::wstring::npos||name.find(L"7900 XTX")!=std::wstring::npos)continue;
   require(adapter.Get()==nullptr,"more than one RX 7900 XT: explicit adapter selection required");
   adapter=a;
   std::wcerr<<L"Adapter: "<<desc.Description<<L", LUID "<<desc.AdapterLuid.HighPart<<L":"<<desc.AdapterLuid.LowPart<<L"\n";
  }
  require(adapter.Get()!=nullptr,"RX 7900 XT not found; refusing to benchmark another adapter");
  ok(D3D12CreateDevice(adapter.Get(),D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(&device)),"D3D12CreateDevice");
  if(debug)ok(device.As(&info),"ID3D12InfoQueue");
  direct.init(device.Get(),D3D12_COMMAND_LIST_TYPE_DIRECT);copy.init(device.Get(),D3D12_COMMAND_LIST_TYPE_COPY);
  ok(direct.q->GetTimestampFrequency(&frequency),"GetTimestampFrequency");require(frequency>0,"zero timestamp frequency");
  D3D12_ROOT_PARAMETER params[2]{};
  params[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_UAV;params[0].Descriptor.ShaderRegister=0;params[0].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
  params[1].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;params[1].Constants.Num32BitValues=2;params[1].Constants.ShaderRegister=0;params[1].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
  D3D12_ROOT_SIGNATURE_DESC desc{};desc.NumParameters=2;desc.pParameters=params;
  ComPtr<ID3DBlob> sig,errors;
  auto h=D3D12SerializeRootSignature(&desc,D3D_ROOT_SIGNATURE_VERSION_1,&sig,&errors);
  if(FAILED(h)&&errors.Get())std::cerr<<static_cast<const char*>(errors->GetBufferPointer())<<"\n";
  ok(h,"serialize root signature");ok(device->CreateRootSignature(0,sig->GetBufferPointer(),sig->GetBufferSize(),IID_PPV_ARGS(&root)),"CreateRootSignature");
  ComPtr<ID3DBlob> shader;errors.Reset();
  h=D3DCompile(HLSL,sizeof(HLSL)-1,nullptr,nullptr,nullptr,"main","cs_5_1",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&shader,&errors);
  if(FAILED(h)&&errors.Get())std::cerr<<static_cast<const char*>(errors->GetBufferPointer())<<"\n";
  ok(h,"D3DCompile");
  D3D12_COMPUTE_PIPELINE_STATE_DESC pd{};pd.pRootSignature=root.Get();pd.CS={shader->GetBufferPointer(),shader->GetBufferSize()};
  ok(device->CreateComputePipelineState(&pd,IID_PPV_ARGS(&pso)),"CreateComputePipelineState");
 }
 void dispatch(ID3D12GraphicsCommandList* list,ID3D12Resource* dst,u32 seed,u32 rounds){
  list->SetPipelineState(pso.Get());list->SetComputeRootSignature(root.Get());list->SetComputeRootUnorderedAccessView(0,dst->GetGPUVirtualAddress());
  const u32 args[2]={seed,rounds};list->SetComputeRoot32BitConstants(1,2,args,0);list->Dispatch(WORDS/64,1,1);
 }
 void verify(ID3D12Resource* readback,u32 n,u32 rounds,u32 repetition){
  D3D12_RANGE read{0,static_cast<SIZE_T>(n*BYTES)};
  void* p=nullptr;ok(readback->Map(0,&read,&p),"Map validation buffer");require(p!=nullptr,"null readback");
  const auto* values=static_cast<const u32*>(p);bool valid=true;
  for(u32 i=0;i<n&&valid;i++)for(u32 j=0;j<WORDS;j++)if(values[static_cast<size_t>(i)*WORDS+j]!=expected(seedFor(repetition,i),rounds,j)){
    std::cerr<<"Wrong output list "<<i<<" word "<<j<<"\n";valid=false;break;
  }
  D3D12_RANGE written{0,0};readback->Unmap(0,&written);
  require(valid,"semantic parity failed");
 }
 void debugCheck(){
  ok(device->GetDeviceRemovedReason(),"device removed");
  if(!info.Get())return;
  const auto count=info->GetNumStoredMessagesAllowedByRetrievalFilter();
  bool valid=true;
  for(u64 i=0;i<count;i++){SIZE_T bytes=0;if(FAILED(info->GetMessage(i,nullptr,&bytes)))continue;
    std::vector<unsigned char> storage(bytes);auto* m=reinterpret_cast<D3D12_MESSAGE*>(storage.data());
    if(SUCCEEDED(info->GetMessage(i,m,&bytes))&&(m->Severity==D3D12_MESSAGE_SEVERITY_ERROR||m->Severity==D3D12_MESSAGE_SEVERITY_CORRUPTION)){std::cerr<<m->pDescription<<"\n";valid=false;}
  }
  info->ClearStoredMessages();require(valid,"D3D12 debug layer reported error");
 }
};
enum class Meter{None,Inline,Deferred};
static const char* modeName(Meter m){return m==Meter::None?"none":m==Meter::Inline?"inline":"deferred";}
static void scopeTrial(Harness& h,u32 n,u32 rounds,u32 rep,bool batch,Meter meter,bool report){
 auto* d=h.device.Get();
 const UINT queries=meter==Meter::None?2:2+2*n;
 D3D12_QUERY_HEAP_DESC qd{};qd.Type=D3D12_QUERY_HEAP_TYPE_TIMESTAMP;qd.Count=queries;
 ComPtr<ID3D12QueryHeap> qh;ok(d->CreateQueryHeap(&qd,IID_PPV_ARGS(&qh)),"CreateQueryHeap");
 auto qr=buffer(d,u64(queries)*8,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
 std::vector<ComPtr<ID3D12Resource>> dst;dst.reserve(n);
 std::vector<List> lists;lists.reserve(n);
 std::vector<ID3D12CommandList*> raw;raw.reserve(n);
 // All allocations and recording excluded from timed work.
 for(u32 i=0;i<n;i++){
  dst.push_back(buffer(d,BYTES,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS));
  lists.emplace_back(d,D3D12_COMMAND_LIST_TYPE_DIRECT);auto* l=lists.back().cmd.Get();
  if(meter!=Meter::None)l->EndQuery(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2+2*i);
  h.dispatch(l,dst.back().Get(),seedFor(rep,i),rounds);
  if(meter!=Meter::None){
   l->EndQuery(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,3+2*i);
   if(meter==Meter::Inline)l->ResolveQueryData(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2+2*i,2,qr.Get(),u64(2+2*i)*8);
  }
  lists.back().close();raw.push_back(l);
 }
 // Fixed head/tail scopes in every arm. Tail cannot resolve uninitialized pairs:
 // all recorded workload lists precede it in this same physical queue.
 List head(d,D3D12_COMMAND_LIST_TYPE_DIRECT),tail(d,D3D12_COMMAND_LIST_TYPE_DIRECT);
 head.cmd->EndQuery(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0);head.close();
 if(meter==Meter::Deferred)tail.cmd->ResolveQueryData(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2,2*n,qr.Get(),16);
 tail.cmd->EndQuery(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,1);
 tail.cmd->ResolveQueryData(qh.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0,2,qr.Get(),0);tail.close();
 const auto start=Clock::now();
 h.direct.execute(head.cmd.Get());
 if(batch)h.direct.q->ExecuteCommandLists(n,raw.data());else for(auto* l:raw)h.direct.execute(l);
 h.direct.execute(tail.cmd.Get());const auto fence=h.direct.signal();
 const auto sent=Clock::now();h.direct.wait(fence);const auto done=Clock::now();
 D3D12_RANGE read{0,static_cast<SIZE_T>(queries)*8};void* data=nullptr;
 ok(qr->Map(0,&read,&data),"Map timestamps");require(data!=nullptr,"null query readback");
 const auto* times=static_cast<const u64*>(data);const u64 a=times[0],b=times[1];
 bool queryGood=b>=a&&b!=0;
 if(meter!=Meter::None)for(u32 i=0;i<n;i++)queryGood=queryGood&&times[2+2*i]>=a&&times[3+2*i]>=times[2+2*i]&&times[3+2*i]<=b;
 D3D12_RANGE nothing{0,0};qr->Unmap(0,&nothing);require(queryGood,"invalid/incomplete timestamp samples");
 // Completed buffer scopes decay to COMMON; CopyBufferRegion uses implicit promotion.
 // Correctness readback is outside timed work, and every word is checked.
 auto rb=buffer(d,n*BYTES,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
 List validate(d,D3D12_COMMAND_LIST_TYPE_DIRECT);
 for(u32 i=0;i<n;i++)validate.cmd->CopyBufferRegion(rb.Get(),i*BYTES,dst[i].Get(),0,BYTES);
 validate.close();h.direct.execute(validate.cmd.Get());h.direct.wait(h.direct.signal());h.verify(rb.Get(),n,rounds,rep);h.debugCheck();
 if(report)std::cout<<"scope,"<<rep<<','<<(batch?"batch":"split")<<','<<modeName(meter)<<','<<n<<','<<rounds<<','<<us(start,sent)<<','<<us(start,done)<<','<<(double(b-a)*1e6/double(h.frequency))<<",1\n";
}
static void handoffTrial(Harness& h,u32 rounds,u32 rep,bool nativeWait,bool report){
 auto* d=h.device.Get();
 auto dst=buffer(d,BYTES,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
 auto rb=buffer(d,BYTES,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
 List producer(d,D3D12_COMMAND_LIST_TYPE_DIRECT),consumer(d,D3D12_COMMAND_LIST_TYPE_COPY);
 h.dispatch(producer.cmd.Get(),dst.Get(),seedFor(rep,0),rounds);
 // Direct->copy queue transition through COMMON. Copy queue promotes buffer to COPY_SOURCE.
 const auto b=transition(dst.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COMMON);
 producer.cmd->ResourceBarrier(1,&b);producer.close();
 consumer.cmd->CopyBufferRegion(rb.Get(),0,dst.Get(),0,BYTES);consumer.close();
 const auto start=Clock::now();
 h.direct.execute(producer.cmd.Get());const auto prod=h.direct.signal();
 if(nativeWait)ok(h.copy.q->Wait(h.direct.fence.Get(),prod),"native GPU queue Wait");
 else h.direct.wait(prod);
 h.copy.execute(consumer.cmd.Get());const auto cons=h.copy.signal();
 const auto sent=Clock::now();h.copy.wait(cons);const auto done=Clock::now();
 h.direct.wait(prod);h.verify(rb.Get(),1,rounds,rep);h.debugCheck();
 // Different queue clocks are never subtracted.
 if(report)std::cout<<"handoff,"<<rep<<','<<(nativeWait?"gpu_wait":"cpu_wait")<<",none,1,"<<rounds<<','<<us(start,sent)<<','<<us(start,done)<<",,1\n";
}
static u32 number(const std::wstring& x,u32 lo,u32 hi){
 size_t end=0;auto v=std::stoul(x,&end);require(end==x.size()&&v>=lo&&v<=hi,"numeric argument outside bounds");return static_cast<u32>(v);
}
int wmain(int argc,wchar_t** argv){
 try{
  u32 n=256,rounds=128,reps=8;bool debug=false;
  for(int i=1;i<argc;i++){
   std::wstring a=argv[i];
   if(a==L"--debug")debug=true;
   else if(a==L"--lists"||a==L"--rounds"||a==L"--reps"){require(i+1<argc,"missing value");const std::wstring v=argv[++i];if(a==L"--lists")n=number(v,1,512);else if(a==L"--rounds")rounds=number(v,1,4096);else reps=number(v,2,100);}
   else throw std::runtime_error("unknown option");
  }
  Harness h(debug);
  std::cout<<std::fixed<<std::setprecision(3)<<"test,rep,execution,meter,lists,rounds,submit_us,fence_wall_us,gpu_span_us,correct\n";
  // Warm all six arms, then rotate order and reverse alternate repeats.
  for(u32 i=0;i<6;i++)scopeTrial(h,n,rounds,0,i>=3,static_cast<Meter>(i%3),false);
  handoffTrial(h,rounds,0,false,false);handoffTrial(h,rounds,0,true,false);
  for(u32 r=0;r<reps;r++){
   for(u32 j=0;j<6;j++){const u32 i=(r+(r%2?5-j:j))%6;scopeTrial(h,n,rounds,r+1,i>=3,static_cast<Meter>(i%3),true);}
   handoffTrial(h,rounds,r+1,r%2!=0,true);handoffTrial(h,rounds,r+1,r%2==0,true);
  }
  return 0;
 }catch(const std::exception& e){std::cerr<<"FAILED: "<<e.what()<<"\n";return 1;}
}
