// R7 D3D12 boundary/observer factorial probe. No proprietary assets.
#define WIN32_LEAN_AND_MEAN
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
#include <cstdio>
#include <cwctype>
#include <iostream>
#include <iomanip>
#include <limits>
#include <stdexcept>
#include <string>
#include <vector>
using Microsoft::WRL::ComPtr;
using Clock=std::chrono::steady_clock;
static void check(HRESULT h,const char* where){
    if(FAILED(h)){char b[128];std::snprintf(b,sizeof(b),"%s HRESULT 0x%08lX",where,static_cast<unsigned long>(h));throw std::runtime_error(b);}
}
static double ms(Clock::duration x){return std::chrono::duration<double,std::milli>(x).count();}
struct Event{
    HANDLE handle=CreateEventW(nullptr,FALSE,FALSE,nullptr);
    Event(){if(!handle)throw std::runtime_error("CreateEventW failed");}
    ~Event(){CloseHandle(handle);}
    Event(const Event&)=delete;Event& operator=(const Event&)=delete;
};
struct Settings{
    std::wstring adapter=L"7900 XT";
    UINT lists=128,words=4096,iterations=32,trials=12;
    bool debug=false,warp=false;
};
static UINT number(const wchar_t* s,UINT low,UINT high){
    std::wstring v(s);size_t n=0;
    if(v.empty()||v.find_first_not_of(L"0123456789")!=std::wstring::npos)throw std::runtime_error("invalid numeric option");
    const auto x=std::stoul(v,&n);if(n!=v.size()||x<low||x>high)throw std::runtime_error("numeric option outside bounds");
    return static_cast<UINT>(x);
}
static Settings options(int argc,wchar_t** argv){
    Settings s;for(int i=1;i<argc;i++){
        const std::wstring k=argv[i];
        if(k==L"--debug"){s.debug=true;continue;}if(k==L"--warp"){s.warp=true;continue;}
        if(++i>=argc)throw std::runtime_error("missing option value");
        if(k==L"--adapter")s.adapter=argv[i];
        else if(k==L"--lists")s.lists=number(argv[i],2,512);
        else if(k==L"--words")s.words=number(argv[i],64,65536);
        else if(k==L"--iterations")s.iterations=number(argv[i],1,256);
        else if(k==L"--trials")s.trials=number(argv[i],4,100);
        else throw std::runtime_error("unknown option");
    }
    if(s.adapter.empty())throw std::runtime_error("empty adapter name");return s;
}
static std::wstring lower(std::wstring s){for(auto& c:s)c=static_cast<wchar_t>(std::towlower(c));return s;}
static ComPtr<ID3D12Resource> buffer(ID3D12Device* dev,UINT64 bytes,D3D12_HEAP_TYPE heap,D3D12_RESOURCE_FLAGS flags,D3D12_RESOURCE_STATES state){
    D3D12_HEAP_PROPERTIES h{};h.Type=heap;h.CreationNodeMask=1;h.VisibleNodeMask=1;
    D3D12_RESOURCE_DESC d{};d.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;d.Width=bytes;d.Height=1;d.DepthOrArraySize=1;d.MipLevels=1;
    d.Format=DXGI_FORMAT_UNKNOWN;d.SampleDesc.Count=1;d.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;d.Flags=flags;
    ComPtr<ID3D12Resource> r;check(dev->CreateCommittedResource(&h,D3D12_HEAP_FLAG_NONE,&d,state,nullptr,IID_PPV_ARGS(&r)),"CreateCommittedResource");return r;
}
struct Recording{
    ComPtr<ID3D12CommandAllocator> allocator;ComPtr<ID3D12GraphicsCommandList> list;
    void make(ID3D12Device* d){
        check(d->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&allocator)),"CreateCommandAllocator");
        check(d->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,allocator.Get(),nullptr,IID_PPV_ARGS(&list)),"CreateCommandList");
        close();
    }
    void reset(){check(allocator->Reset(),"allocator Reset");check(list->Reset(allocator.Get(),nullptr),"list Reset");}
    void close(){check(list->Close(),"Close");}
};
static constexpr char shader[]=R"(
RWStructuredBuffer<uint> output : register(u0);
cbuffer Params : register(b0) { uint seed; uint count; uint iterations; }
[numthreads(64,1,1)]
void main(uint3 id:SV_DispatchThreadID) {
    uint i=id.x; if(i>=count)return;
    uint x=(i^seed)*1664525u+1013904223u;
    [loop] for(uint j=0;j<iterations;++j){x^=x<<13;x^=x>>17;x^=x<<5;x+=j*0x9e3779b9u+seed;}
    output[i]=x;
}
)";
static uint32_t expected(uint32_t i,uint32_t seed,UINT iterations){
    uint32_t x=(i^seed)*1664525u+1013904223u;
    for(UINT j=0;j<iterations;j++){x^=x<<13;x^=x>>17;x^=x<<5;x+=j*0x9e3779b9u+seed;}return x;
}
static uint32_t seed_for(uint32_t nonce,UINT i){return nonce*747796405u+i*2891336453u+17u;}
struct Lab{
    Settings s;ComPtr<ID3D12Device> device;ComPtr<ID3D12CommandQueue> queue;ComPtr<ID3D12Fence> fence;
    ComPtr<ID3D12RootSignature> root;ComPtr<ID3D12PipelineState> pso;ComPtr<ID3D12QueryHeap> queries,outerQueries;
    ComPtr<ID3D12Resource> queryBack,outerBack,outputBack;ComPtr<ID3D12InfoQueue> messages;
    std::vector<ComPtr<ID3D12Resource>> outputs;std::vector<Recording> recordings;std::vector<ID3D12CommandList*> nativeLists;
    Recording start,end,verify;Event event;UINT64 fenceValue=0,frequency=0,bytes=0;
    explicit Lab(Settings settings):s(settings){
        if(s.debug){ComPtr<ID3D12Debug> debug;check(D3D12GetDebugInterface(IID_PPV_ARGS(&debug)),"debug layer unavailable");debug->EnableDebugLayer();}
        ComPtr<IDXGIFactory6> factory;check(CreateDXGIFactory2(s.debug?DXGI_CREATE_FACTORY_DEBUG:0,IID_PPV_ARGS(&factory)),"CreateDXGIFactory2");
        ComPtr<IDXGIAdapter1> adapter;
        if(s.warp)check(factory->EnumWarpAdapter(IID_PPV_ARGS(&adapter)),"EnumWarpAdapter");
        else for(UINT i=0;;i++){
            ComPtr<IDXGIAdapter1> a;auto hr=factory->EnumAdapterByGpuPreference(i,DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,IID_PPV_ARGS(&a));
            if(hr==DXGI_ERROR_NOT_FOUND)break;check(hr,"EnumAdapterByGpuPreference");DXGI_ADAPTER_DESC1 desc{};check(a->GetDesc1(&desc),"GetDesc1");
            if(!(desc.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)&&desc.VendorId==0x1002&&lower(desc.Description).find(lower(s.adapter))!=std::wstring::npos){adapter=a;break;}
        }
        if(!adapter)throw std::runtime_error("requested physical AMD adapter not found; no automatic WARP substitution");
        DXGI_ADAPTER_DESC1 ad{};check(adapter->GetDesc1(&ad),"adapter description");
        std::wcerr<<L"adapter="<<ad.Description<<L" vendor="<<std::hex<<ad.VendorId<<L" device="<<ad.DeviceId<<L" luid="<<ad.AdapterLuid.HighPart<<L":"<<ad.AdapterLuid.LowPart<<std::dec<<L" warp="<<s.warp<<L" debug="<<s.debug<<L"\n";
        check(D3D12CreateDevice(adapter.Get(),D3D_FEATURE_LEVEL_11_0,IID_PPV_ARGS(&device)),"D3D12CreateDevice");
        if(s.debug)check(device.As(&messages),"debug message queue");
        D3D12_COMMAND_QUEUE_DESC q{};q.Type=D3D12_COMMAND_LIST_TYPE_DIRECT;
        check(device->CreateCommandQueue(&q,IID_PPV_ARGS(&queue)),"CreateCommandQueue");
        check(queue->GetTimestampFrequency(&frequency),"GetTimestampFrequency");if(!frequency)throw std::runtime_error("zero GPU timestamp frequency");
        check(device->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)),"CreateFence");
        D3D12_ROOT_PARAMETER params[2]{};
        params[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_UAV;params[0].Descriptor.ShaderRegister=0;params[0].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
        params[1].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;params[1].Constants.ShaderRegister=0;params[1].Constants.Num32BitValues=3;params[1].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
        D3D12_ROOT_SIGNATURE_DESC rs{};rs.NumParameters=2;rs.pParameters=params;
        ComPtr<ID3DBlob> encoded,err;check(D3D12SerializeRootSignature(&rs,D3D_ROOT_SIGNATURE_VERSION_1,&encoded,&err),"D3D12SerializeRootSignature");
        check(device->CreateRootSignature(0,encoded->GetBufferPointer(),encoded->GetBufferSize(),IID_PPV_ARGS(&root)),"CreateRootSignature");
        ComPtr<ID3DBlob> bytecode;err.Reset();
        const auto compile=D3DCompile(shader,sizeof(shader)-1,"queue_lab",nullptr,nullptr,"main","cs_5_1",D3DCOMPILE_ENABLE_STRICTNESS|D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&bytecode,&err);
        if(FAILED(compile)&&err)std::cerr.write(static_cast<const char*>(err->GetBufferPointer()),static_cast<std::streamsize>(err->GetBufferSize()));check(compile,"D3DCompile");
        D3D12_COMPUTE_PIPELINE_STATE_DESC ps{};ps.pRootSignature=root.Get();ps.CS={bytecode->GetBufferPointer(),bytecode->GetBufferSize()};
        check(device->CreateComputePipelineState(&ps,IID_PPV_ARGS(&pso)),"CreateComputePipelineState");
        D3D12_QUERY_HEAP_DESC qh{};qh.Type=D3D12_QUERY_HEAP_TYPE_TIMESTAMP;qh.Count=2*s.lists;
        check(device->CreateQueryHeap(&qh,IID_PPV_ARGS(&queries)),"per-list query heap");qh.Count=2;
        check(device->CreateQueryHeap(&qh,IID_PPV_ARGS(&outerQueries)),"outer query heap");
        queryBack=buffer(device.Get(),UINT64(s.lists)*16,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_FLAG_NONE,D3D12_RESOURCE_STATE_COPY_DEST);
        outerBack=buffer(device.Get(),16,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_FLAG_NONE,D3D12_RESOURCE_STATE_COPY_DEST);
        bytes=UINT64(s.words)*4;outputBack=buffer(device.Get(),bytes*s.lists,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_FLAG_NONE,D3D12_RESOURCE_STATE_COPY_DEST);
        // Distinct committed resources, one writer each: no alias or inter-list state dependency.
        outputs.reserve(s.lists);recordings.resize(s.lists);nativeLists.reserve(s.lists);
        for(UINT i=0;i<s.lists;i++){
            outputs.push_back(buffer(device.Get(),bytes,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COMMON));
            recordings[i].make(device.Get());nativeLists.push_back(recordings[i].list.Get());
        }
        start.make(device.Get());end.make(device.Get());verify.make(device.Get());
        start.reset();start.list->EndQuery(outerQueries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0);start.close();
        end.reset();end.list->EndQuery(outerQueries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,1);
        end.list->ResolveQueryData(outerQueries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0,2,outerBack.Get(),0);end.close();
        // Buffer decay to COMMON and source promotion in a later Execute scope.
        verify.reset();for(UINT i=0;i<s.lists;i++)verify.list->CopyBufferRegion(outputBack.Get(),bytes*i,outputs[i].Get(),0,bytes);verify.close();
        debug_check();
    }
    void debug_check(){
        if(!messages)return;
        for(UINT64 i=0,n=messages->GetNumStoredMessagesAllowedByRetrievalFilter();i<n;i++){
            SIZE_T size=0;check(messages->GetMessage(i,nullptr,&size),"GetMessage size");std::vector<unsigned char> data(size);
            auto* m=reinterpret_cast<D3D12_MESSAGE*>(data.data());check(messages->GetMessage(i,m,&size),"GetMessage");
            if(m->Severity==D3D12_MESSAGE_SEVERITY_ERROR||m->Severity==D3D12_MESSAGE_SEVERITY_CORRUPTION)throw std::runtime_error(m->pDescription);
        }
        messages->ClearStoredMessages();
    }
    void one(ID3D12CommandList* list){queue->ExecuteCommandLists(1,&list);}
    void complete(){
        check(queue->Signal(fence.Get(),++fenceValue),"Signal");auto done=fence->GetCompletedValue();
        if(done==std::numeric_limits<UINT64>::max())throw std::runtime_error("device removed");
        if(done<fenceValue){
            check(fence->SetEventOnCompletion(fenceValue,event.handle),"SetEventOnCompletion");
            if(WaitForSingleObject(event.handle,30000)!=WAIT_OBJECT_0)throw std::runtime_error("GPU fence timeout");
        }
        done=fence->GetCompletedValue();if(done==std::numeric_limits<UINT64>::max()||done<fenceValue)throw std::runtime_error("invalid fence completion");
        check(device->GetDeviceRemovedReason(),"GetDeviceRemovedReason");
    }
    std::vector<uint64_t> timestamps(ID3D12Resource* r,size_t count){
        D3D12_RANGE range{0,count*sizeof(uint64_t)};void* mapped=nullptr;
        check(r->Map(0,&range,&mapped),"Map timestamps");if(!mapped)throw std::runtime_error("null timestamps");
        auto* p=static_cast<const uint64_t*>(mapped);std::vector<uint64_t> result(p,p+count);
        D3D12_RANGE written{0,0};r->Unmap(0,&written);return result;
    }
    void validate(uint32_t nonce){
        one(verify.list.Get());complete();D3D12_RANGE range{0,static_cast<SIZE_T>(bytes*s.lists)};void* mapped=nullptr;
        check(outputBack->Map(0,&range,&mapped),"Map output");if(!mapped)throw std::runtime_error("null output");
        auto* data=static_cast<const uint32_t*>(mapped);bool good=true;UINT badList=0,badWord=0;
        for(UINT i=0;i<s.lists&&good;i++)for(UINT j=0;j<s.words;j++)if(data[size_t(i)*s.words+j]!=expected(j,seed_for(nonce,i),s.iterations)){good=false;badList=i;badWord=j;break;}
        D3D12_RANGE written{0,0};outputBack->Unmap(0,&written);
        if(!good)throw std::runtime_error("incorrect output at list "+std::to_string(badList)+", word "+std::to_string(badWord));
        debug_check();
    }
    void trial(UINT round,UINT mode,uint32_t nonce,bool emit){
        const bool batch=(mode&1)!=0,meter=(mode&2)!=0;const auto recording=Clock::now();
        for(UINT i=0;i<s.lists;i++){
            auto& r=recordings[i];r.reset();auto* l=r.list.Get();
            if(meter)l->EndQuery(queries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2*i);
            l->SetComputeRootSignature(root.Get());l->SetPipelineState(pso.Get());l->SetComputeRootUnorderedAccessView(0,outputs[i]->GetGPUVirtualAddress());
            const UINT params[]={seed_for(nonce,i),s.words,s.iterations};l->SetComputeRoot32BitConstants(1,3,params,0);l->Dispatch((s.words+63)/64,1,1);
            if(meter){l->EndQuery(queries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2*i+1);l->ResolveQueryData(queries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2*i,2,queryBack.Get(),UINT64(i)*16);}
            r.close();
        }
        const double recordMs=ms(Clock::now()-recording);const auto wallStart=Clock::now();one(start.list.Get());const auto submitStart=Clock::now();
        if(batch)queue->ExecuteCommandLists(s.lists,nativeLists.data());else for(auto* l:nativeLists)one(l);
        const double submitMs=ms(Clock::now()-submitStart);one(end.list.Get());complete();const double wallMs=ms(Clock::now()-wallStart);
        const auto outer=timestamps(outerBack.Get(),2);
        if(outer[1]<outer[0]||outer[0]==0)throw std::runtime_error("invalid outer timestamp pair");
        const double gpuMs=double(outer[1]-outer[0])*1000.0/double(frequency);double sum=0;
        if(meter){
            const auto all=timestamps(queryBack.Get(),size_t(s.lists)*2);
            for(UINT i=0;i<s.lists;i++){
                if(all[2*i]==0||all[2*i+1]<all[2*i]||all[2*i]<outer[0]||all[2*i+1]>outer[1])throw std::runtime_error("invalid per-list timestamps");
                sum+=double(all[2*i+1]-all[2*i])*1000.0/double(frequency);
            }
        }
        // Every trial writes a different deterministic nonce. Full output is
        // checked after the timed interval, so stale output cannot pass.
        validate(nonce);
        if(emit)std::cout<<round<<','<<mode<<','<<(batch?s.lists:1)<<','<<meter<<','<<s.lists<<','<<s.words<<','<<s.iterations<<','<<std::fixed<<std::setprecision(6)<<recordMs<<','<<submitMs<<','<<gpuMs<<','<<wallMs<<','<<sum<<','<<UINT64(s.lists)*s.words<<','<<s.warp<<','<<s.debug<<'\n';
    }
};
int wmain(int argc,wchar_t** argv){
    try{
        Settings s=options(argc,argv);Lab lab(s);uint32_t nonce=1;
        for(UINT m=0;m<4;m++)lab.trial(0,m,nonce++,false);
        std::cout<<"round,mode,group_size,per_list_meter,lists,words,iterations,record_ms,cpu_submit_ms,gpu_envelope_ms,wall_ms,per_list_sum_ms,verified_words,warp,debug\n";
        for(UINT round=0;round<s.trials;round++)for(UINT pos=0;pos<4;pos++)lab.trial(round,(round+pos)%4,nonce++,true);
        return 0;
    }catch(const std::exception& e){std::cerr<<"FAILED: "<<e.what()<<'\n';return 1;}
}
