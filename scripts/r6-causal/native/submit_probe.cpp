// Native RDNA3/D3D12 experiment: same dispatches, outputs, and states;
// vary ExecuteCommandLists calls and command-list recording granularity.
// No game data, no changes to the installed runtime, no elevated privileges.
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <d3d12sdklayers.h>
#include <cstdio>
#include <utility>
#include <dxgi1_6.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <iomanip>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>
using Microsoft::WRL::ComPtr;
using Clock = std::chrono::steady_clock;
static double ms(Clock::time_point a, Clock::time_point b) {
    return std::chrono::duration<double, std::milli>(b-a).count();
}
static void hr(HRESULT h, const char* where) {
    if (FAILED(h)) {
        char code[32]{};
        sprintf_s(code, "0x%08lx", static_cast<unsigned long>(h));
        throw std::runtime_error(std::string(where)+": "+code);
    }
}
struct Event {
    HANDLE h=CreateEventW(nullptr,FALSE,FALSE,nullptr);
    Event(){if(!h)throw std::runtime_error("CreateEvent failed");}
    ~Event(){CloseHandle(h);}
    Event(const Event&)=delete; Event& operator=(const Event&)=delete;
};
struct Options {
    unsigned dispatches=256, words=4096, loops=16, reps=7;
    std::wstring adapter=L"7900 XT";
    bool debug=false;
};
static unsigned parse_number(const std::wstring& s) {
    size_t p=0; unsigned long long x=std::stoull(s,&p);
    if(p!=s.size()||x>std::numeric_limits<unsigned>::max())
        throw std::runtime_error("Invalid numeric argument");
    return static_cast<unsigned>(x);
}
static Options parse(int argc,wchar_t** argv) {
    Options o;
    for(int i=1;i<argc;++i){
        std::wstring k=argv[i];
        if(k==L"--debug"){o.debug=true;continue;}
        if(i+1>=argc)throw std::runtime_error("Missing argument value");
        std::wstring v=argv[++i];
        if(k==L"--adapter")o.adapter=v;
        else if(k==L"--dispatches")o.dispatches=parse_number(v);
        else if(k==L"--words")o.words=parse_number(v);
        else if(k==L"--loops")o.loops=parse_number(v);
        else if(k==L"--reps")o.reps=parse_number(v);
        else throw std::runtime_error("Unknown option");
    }
    const uint64_t work=uint64_t(o.dispatches)*o.words*o.loops;
    if(o.adapter.empty()||o.dispatches<1||o.dispatches>512||
       o.words<64||o.words>65536||o.loops<1||o.loops>128||
       o.reps<1||o.reps>30||work>(1ull<<26))
        throw std::runtime_error("Outside bounded workload limits");
    return o;
}
struct Recorded {
    ComPtr<ID3D12CommandAllocator> allocator;
    std::vector<ComPtr<ID3D12GraphicsCommandList>> kept;
    std::vector<ID3D12CommandList*> lists;
    unsigned per_list=0;
};
struct Mode { const char* name; size_t layout; unsigned batch; };
static uint32_t expected_word(uint32_t tag,uint32_t i,unsigned loops) {
    uint32_t v=(i ^ (tag*0x9e3779b9u))+0x7f4a7c15u;
    for(unsigned j=0;j<loops;j++) v=(v^(v>>13))*0x85ebca6bu+0x9e3779b9u+j;
    return v;
}
static D3D12_RESOURCE_DESC buffer_desc(uint64_t bytes,D3D12_RESOURCE_FLAGS flags) {
    D3D12_RESOURCE_DESC d{};
    d.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER; d.Width=bytes; d.Height=1;
    d.DepthOrArraySize=1; d.MipLevels=1; d.Format=DXGI_FORMAT_UNKNOWN;
    d.SampleDesc.Count=1; d.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR; d.Flags=flags;
    return d;
}
static D3D12_RESOURCE_BARRIER transition(ID3D12Resource* r,
     D3D12_RESOURCE_STATES a,D3D12_RESOURCE_STATES b) {
    D3D12_RESOURCE_BARRIER x{}; x.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    x.Transition.pResource=r; x.Transition.Subresource=D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    x.Transition.StateBefore=a; x.Transition.StateAfter=b; return x;
}
class Probe {
    Options o;
    ComPtr<ID3D12Device> dev;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12Fence> done,gate;
    uint64_t fence_serial=0, gate_serial=0, frequency=0;
    Event completed;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12PipelineState> pso;
    ComPtr<ID3D12QueryHeap> query;
    ComPtr<ID3D12Resource> stamps,readback,poison;
    std::vector<ComPtr<ID3D12Resource>> outputs;
    std::vector<uint32_t> reference;
    Recorded begin,end,check,prefill;
    std::vector<Recorded> layouts;
    ComPtr<ID3D12InfoQueue> info;
    uint64_t bytes_per_output=0;
    ComPtr<ID3D12Resource> buffer(uint64_t bytes,D3D12_HEAP_TYPE type,
                                D3D12_RESOURCE_STATES state,D3D12_RESOURCE_FLAGS flags=D3D12_RESOURCE_FLAG_NONE) {
        D3D12_HEAP_PROPERTIES heap{}; heap.Type=type;
        heap.CreationNodeMask=1; heap.VisibleNodeMask=1;
        auto desc=buffer_desc(bytes,flags);
        ComPtr<ID3D12Resource> r;
        hr(dev->CreateCommittedResource(&heap,D3D12_HEAP_FLAG_NONE,&desc,state,nullptr,IID_PPV_ARGS(&r)),"CreateCommittedResource");
        return r;
    }
    Recorded make(unsigned per_list=0) {
        Recorded r; r.per_list=per_list;
        hr(dev->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&r.allocator)),"CreateCommandAllocator");
        return r;
    }
    template<class F> void append(Recorded& r,F&& f) {
        ComPtr<ID3D12GraphicsCommandList> list;
        hr(dev->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,r.allocator.Get(),nullptr,IID_PPV_ARGS(&list)),"CreateCommandList");
        f(list.Get()); hr(list->Close(),"Close command list");
        r.lists.push_back(list.Get()); r.kept.push_back(std::move(list));
    }
    void submit(const Recorded& r,unsigned batch) {
        if(batch==0)throw std::runtime_error("Zero batch");
        for(size_t i=0;i<r.lists.size();i+=batch) {
            const UINT n=static_cast<UINT>(std::min<size_t>(batch,r.lists.size()-i));
            queue->ExecuteCommandLists(n,r.lists.data()+i);
        }
    }
    void wait_done() {
        const uint64_t value=++fence_serial;
        hr(queue->Signal(done.Get(),value),"queue Signal");
        hr(done->SetEventOnCompletion(value,completed.h),"SetEventOnCompletion");
        DWORD status=WaitForSingleObject(completed.h,15000);
        if(status!=WAIT_OBJECT_0) {
            hr(dev->GetDeviceRemovedReason(),"Device removed while waiting");
            throw std::runtime_error("Native fence timed out");
        }
        const uint64_t actual=done->GetCompletedValue();
        if(actual==UINT64_MAX||actual<value) {
            hr(dev->GetDeviceRemovedReason(),"Device removed");
            throw std::runtime_error("Fence completion invalid");
        }
    }
    void debug_errors() {
        if(!info)return;
        const auto count=info->GetNumStoredMessagesAllowedByRetrievalFilter();
        for(UINT64 i=0;i<count;i++){
            SIZE_T size=0; hr(info->GetMessage(i,nullptr,&size),"GetMessage size");
            if(!size)continue;
            std::vector<unsigned char> raw(size);
            auto* m=reinterpret_cast<D3D12_MESSAGE*>(raw.data());
            hr(info->GetMessage(i,m,&size),"GetMessage");
            if(m->Severity==D3D12_MESSAGE_SEVERITY_CORRUPTION||m->Severity==D3D12_MESSAGE_SEVERITY_ERROR)
                throw std::runtime_error(std::string("D3D12 debug: ")+m->pDescription);
        }
        info->ClearStoredMessages();
    }
    void verify(bool expect_poison=false) {
        submit(check,1); wait_done();
        const SIZE_T bytes=reference.size()*sizeof(uint32_t);
        D3D12_RANGE range{0,bytes}, empty{0,0}; void* data=nullptr;
        hr(readback->Map(0,&range,&data),"Map verification");
        const auto* words=static_cast<const uint32_t*>(data);
        size_t bad=reference.size();
        // Complemented prefill makes an omitted/replayed dispatch observable,
        // even though the useful workload and output remain constant between modes.
        if(expect_poison || std::memcmp(words,reference.data(),bytes)!=0){
            for(size_t i=0;i<reference.size();i++){
                uint32_t want=expect_poison?~reference[i]:reference[i];
                if(words[i]!=want){bad=i;break;}
            }
        }
        uint32_t actual=bad<reference.size()?words[bad]:0;
        readback->Unmap(0,&empty);
        if(bad<reference.size())
            throw std::runtime_error("Output mismatch at word "+std::to_string(bad)+
                ", expected "+std::to_string(expect_poison?~reference[bad]:reference[bad])+", got "+std::to_string(actual));
        debug_errors();
    }
public:
    explicit Probe(Options options):o(std::move(options)) {
        if(o.debug) {
            ComPtr<ID3D12Debug> dbg; hr(D3D12GetDebugInterface(IID_PPV_ARGS(&dbg)),"D3D12 debug layer");
            dbg->EnableDebugLayer();
        }
        ComPtr<IDXGIFactory4> factory;
        hr(CreateDXGIFactory2(o.debug?DXGI_CREATE_FACTORY_DEBUG:0,IID_PPV_ARGS(&factory)),"CreateDXGIFactory2");
        ComPtr<IDXGIAdapter1> chosen; DXGI_ADAPTER_DESC1 chosen_desc{};
        for(UINT i=0;;i++){
            ComPtr<IDXGIAdapter1> a; HRESULT h=factory->EnumAdapters1(i,&a);
            if(h==DXGI_ERROR_NOT_FOUND)break; hr(h,"EnumAdapters1");
            DXGI_ADAPTER_DESC1 d{}; hr(a->GetDesc1(&d),"GetDesc1");
            if(d.VendorId==0x1002&&!(d.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)&&
               std::wstring(d.Description).find(o.adapter)!=std::wstring::npos){
                if(chosen)throw std::runtime_error("Ambiguous adapter match; give a more specific --adapter");
                chosen=a;chosen_desc=d;
            }
        }
        if(!chosen)throw std::runtime_error("Requested AMD hardware adapter was not found");
        hr(D3D12CreateDevice(chosen.Get(),D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(&dev)),"D3D12CreateDevice");
        std::wcerr<<L"adapter="<<chosen_desc.Description<<L" vendor="<<chosen_desc.VendorId
                  <<L" device="<<chosen_desc.DeviceId<<L" LUID="<<chosen_desc.AdapterLuid.HighPart
                  <<L":"<<chosen_desc.AdapterLuid.LowPart<<L" local_bytes="<<chosen_desc.DedicatedVideoMemory<<L"\n";
        LARGE_INTEGER version{};
        if(SUCCEEDED(chosen->CheckInterfaceSupport(__uuidof(IDXGIDevice),&version)))
            std::cerr<<"driver_version_raw="<<static_cast<uint64_t>(version.QuadPart)<<"\n";
        if(o.debug)hr(dev.As(&info),"ID3D12InfoQueue");
        D3D12_COMMAND_QUEUE_DESC q{};q.Type=D3D12_COMMAND_LIST_TYPE_DIRECT;
        hr(dev->CreateCommandQueue(&q,IID_PPV_ARGS(&queue)),"CreateCommandQueue");
        hr(queue->GetTimestampFrequency(&frequency),"GetTimestampFrequency");
        if(!frequency)throw std::runtime_error("Zero timestamp frequency");
        hr(dev->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&done)),"CreateFence");
        hr(dev->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&gate)),"Create gate");
        D3D12_ROOT_PARAMETER p[2]{};
        p[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        p[0].Constants={0,0,4}; p[0].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
        p[1].ParameterType=D3D12_ROOT_PARAMETER_TYPE_UAV;
        p[1].Descriptor={0,0}; p[1].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
        D3D12_ROOT_SIGNATURE_DESC rd{};rd.NumParameters=2;rd.pParameters=p;
        ComPtr<ID3DBlob> sig,error,shader;
        hr(D3D12SerializeRootSignature(&rd,D3D_ROOT_SIGNATURE_VERSION_1,&sig,&error),"SerializeRootSignature");
        hr(dev->CreateRootSignature(0,sig->GetBufferPointer(),sig->GetBufferSize(),IID_PPV_ARGS(&root)),"CreateRootSignature");
        constexpr char src[]=R"HLSL(
RWByteAddressBuffer dst : register(u0);
cbuffer Params : register(b0) { uint tag; uint count; uint loops; uint pad; }
[numthreads(64,1,1)] void main(uint3 t : SV_DispatchThreadID) {
    uint i=t.x; if(i>=count)return;
    uint v=(i ^ (tag*0x9e3779b9u))+0x7f4a7c15u;
    [loop] for(uint j=0;j<loops;j++) v=(v^(v>>13))*0x85ebca6bu+0x9e3779b9u+j;
    dst.Store(4*i,v);
}
)HLSL";
        HRESULT compiled=D3DCompile(src,sizeof(src)-1,"probe.hlsl",nullptr,nullptr,"main","cs_5_1",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&shader,&error);
        if(FAILED(compiled)&&error)std::cerr<<static_cast<const char*>(error->GetBufferPointer())<<"\n";
        hr(compiled,"D3DCompile");
        D3D12_COMPUTE_PIPELINE_STATE_DESC ps{};ps.pRootSignature=root.Get();
        ps.CS={shader->GetBufferPointer(),shader->GetBufferSize()};
        hr(dev->CreateComputePipelineState(&ps,IID_PPV_ARGS(&pso)),"CreateComputePipelineState");
        bytes_per_output=uint64_t(o.words)*4;
        reference.resize(size_t(o.dispatches)*o.words);
        for(unsigned i=0;i<o.dispatches;i++){
            outputs.push_back(buffer(bytes_per_output,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_COMMON,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS));
            for(unsigned j=0;j<o.words;j++)reference[size_t(i)*o.words+j]=expected_word(i+1,j,o.loops);
        }
        readback=buffer(bytes_per_output*o.dispatches,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
        poison=buffer(bytes_per_output*o.dispatches,D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ);
        {
            D3D12_RANGE no_read{0,0}; void* data=nullptr;
            hr(poison->Map(0,&no_read,&data),"Map poison upload");
            auto* dst=static_cast<uint32_t*>(data);
            for(size_t i=0;i<reference.size();i++)dst[i]=~reference[i];
            D3D12_RANGE written{0,reference.size()*sizeof(uint32_t)};
            poison->Unmap(0,&written);
        }
        stamps=buffer(16,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
        D3D12_QUERY_HEAP_DESC qh{};qh.Type=D3D12_QUERY_HEAP_TYPE_TIMESTAMP;qh.Count=2;
        hr(dev->CreateQueryHeap(&qh,IID_PPV_ARGS(&query)),"CreateQueryHeap");
        begin=make();append(begin,[&](auto* l){l->EndQuery(query.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0);});
        end=make();append(end,[&](auto* l){l->EndQuery(query.Get(),D3D12_QUERY_TYPE_TIMESTAMP,1);
            l->ResolveQueryData(query.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0,2,stamps.Get(),0);});
        // Buffers decay to COMMON at a completed ExecuteCommandLists scope.
        // Prefill, verification and workload have distinct completed scopes;
        // within a workload each output is accessed exactly once and independently.
        prefill=make();append(prefill,[&](auto* l){
            for(unsigned i=0;i<o.dispatches;i++)
                l->CopyBufferRegion(outputs[i].Get(),0,poison.Get(),bytes_per_output*i,bytes_per_output);
        });
        check=make();append(check,[&](auto* l){
            for(unsigned i=0;i<o.dispatches;i++)
                l->CopyBufferRegion(readback.Get(),bytes_per_output*i,outputs[i].Get(),0,bytes_per_output);
        });
        for(unsigned granularity:{1u,4u,16u,64u,512u}){
            Recorded r=make(granularity);
            for(unsigned first=0;first<o.dispatches;first+=granularity)append(r,[&](auto* l){
                // COMMON promotion to UAV is legal for buffers. Each output
                // is distinct; no dependence on decay between dispatches.
                l->SetPipelineState(pso.Get());l->SetComputeRootSignature(root.Get());
                for(unsigned i=first;i<std::min(o.dispatches,first+granularity);i++){
                    uint32_t params[4]={i+1,o.words,o.loops,0};
                    l->SetComputeRoot32BitConstants(0,4,params,0);
                    l->SetComputeRootUnorderedAccessView(1,outputs[i]->GetGPUVirtualAddress());
                    l->Dispatch((o.words+63)/64,1,1);
                }
            });
            layouts.push_back(std::move(r));
        }
        debug_errors();
        std::cerr<<"dispatches="<<o.dispatches<<" words="<<o.words<<" loops="<<o.loops
                 <<" timestamp_hz="<<frequency<<" debug="<<o.debug<<"\n";
    }
    void sample(const Mode& mode,bool gated,int rep) {
        const auto& workload=layouts.at(mode.layout);
        const unsigned calls=static_cast<unsigned>((workload.lists.size()+mode.batch-1)/mode.batch);
        // Prove the outputs really contain poison before the measured work.
        // Both preparation and verification are outside the measured bracket.
        submit(prefill,1);wait_done();verify(true);
        Event cancel; std::atomic<bool> forced=false;
        std::atomic<HRESULT> watchdog_hr{S_OK};
        std::thread watchdog;
        uint64_t value=0;
        // Gate all work until submitted to separate GPU submission cost from host feed.
        // A watchdog opens it if a driver blocks enqueueing; reject that sample.
        if(gated){
            value=++gate_serial;
            watchdog=std::thread([&,value]{
                DWORD status=WaitForSingleObject(cancel.h,2000);
                if(status!=WAIT_OBJECT_0){
                    forced.store(true,std::memory_order_release);
                    watchdog_hr.store(gate->Signal(value),std::memory_order_release);
                }
            });
        }
        auto release=[&](){
            if(watchdog.joinable()){
                SetEvent(cancel.h);watchdog.join();
                HRESULT h=gate->Signal(value); hr(h,"release gate");
                hr(watchdog_hr.load(std::memory_order_acquire),"watchdog gate");
            }
        };
        auto wall_start=Clock::now(),a=wall_start,b=wall_start;
        try {
            if(gated)hr(queue->Wait(gate.Get(),value),"queue gate Wait");
            submit(begin,1);
            a=Clock::now();submit(workload,mode.batch);b=Clock::now();
            submit(end,1);
            release();
            wait_done();
        } catch(...) {if(watchdog.joinable()){SetEvent(cancel.h);watchdog.join();(void)gate->Signal(value);}throw;}
        auto wall_end=Clock::now();
        D3D12_RANGE range{0,16},empty{0,0};void* data=nullptr;
        hr(stamps->Map(0,&range,&data),"Map timestamps");
        uint64_t ticks[2]{};std::memcpy(ticks,data,16);stamps->Unmap(0,&empty);
        if(ticks[1]<ticks[0])throw std::runtime_error("Reversed GPU timestamps");
        verify();
        std::cout<<mode.name<<','<<(gated?"queued":"live")<<','<<rep<<','
          <<o.dispatches<<','<<o.words<<','<<o.loops<<','<<workload.lists.size()<<','<<calls<<','
          <<std::fixed<<std::setprecision(6)<<ms(a,b)<<','<<double(ticks[1]-ticks[0])*1000.0/double(frequency)
          <<','<<ms(wall_start,wall_end)<<','<<(!forced.load(std::memory_order_acquire)?1:0)<<",1,"<<o.debug<<"\n";
        std::cout.flush();
    }
    void run(){
        const std::vector<Mode> modes={
            {"separate",0,1},{"batch4",0,4},{"batch16",0,16},{"batch64",0,64},
            {"batchall",0,512},{"fused4",1,512},{"fused16",2,512},{"fused64",3,512},{"fusedall",4,512}};
        std::cout<<"mode,feed,rep,dispatches,words,loops,lists,execute_calls,enqueue_ms,gpu_bracket_ms,wall_ms,valid,verified,debug\n";
        // Each row has identical useful dispatch work and is checked byte-for-byte.
        // rep=-1 is warm-up; interleave directions and rotate order thereafter.
        for(int rep=-1;rep<static_cast<int>(o.reps);rep++){
            for(unsigned pass=0;pass<2;pass++){
                bool gated=(pass+(rep+1))%2==0;
                for(size_t j=0;j<modes.size();j++){
                    size_t pos=(j+static_cast<size_t>(rep+1))%modes.size();
                    if(rep>=0&&rep%2)pos=modes.size()-1-pos;
                    sample(modes[pos],gated,rep);
                }
            }
        }
    }
};
int wmain(int argc,wchar_t** argv) {
    try { Probe p(parse(argc,argv));p.run();return 0; }
    catch(const std::exception& e){std::cerr<<"probe failed: "<<e.what()<<"\n";return 1;}
}
