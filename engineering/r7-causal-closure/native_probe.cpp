// Independent synthetic D3D12 calibration, not title workload.
// Requires Windows SDK with enhanced barriers and MSVC x64. No driver or system modifications.
// Build from x64 Native Tools Command Prompt:
// cl /nologo /std:c++17 /EHsc /O2 /W4 native_probe.cpp d3d12.lib dxgi.lib d3dcompiler.lib
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <d3d12sdklayers.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstring>
#include <iomanip>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>
#include <vector>
#include <utility>
using Microsoft::WRL::ComPtr;
static void hr(HRESULT h, const char* what) {
    if (FAILED(h)) throw std::runtime_error(std::string(what) + " HRESULT " + std::to_string(static_cast<unsigned long>(h)));
}
static void need(bool x,const char* what){ if(!x)throw std::runtime_error(what); }
static int64_t qpc(){LARGE_INTEGER x{};need(QueryPerformanceCounter(&x)!=0,"QPC");return x.QuadPart;}
static double elapsed(int64_t a,int64_t b){LARGE_INTEGER f{};need(QueryPerformanceFrequency(&f)!=0,"QPF");return double(b-a)*1000000.0/double(f.QuadPart);}
struct Handle {
    HANDLE h=CreateEventW(nullptr,FALSE,FALSE,nullptr);
    Handle(){need(h!=nullptr,"CreateEvent");}
    ~Handle(){if(h)CloseHandle(h);}
    Handle(const Handle&)=delete;Handle& operator=(const Handle&)=delete;
};
enum class Scope { CommonGlobal, UavGlobal, UavBuffer };
static const char* label(Scope x){
    switch(x){case Scope::CommonGlobal:return "global-common";case Scope::UavGlobal:return "global-uav";case Scope::UavBuffer:return "buffer-uav";}
    throw std::runtime_error("invalid scope");
}
struct Recorded {
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList7> list;
};
struct Rig {
    ComPtr<ID3D12Device> device;
    ComPtr<IDXGIAdapter1> adapter;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12Fence> fence;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12PipelineState> pso;
    ComPtr<ID3D12QueryHeap> queries;
    ComPtr<ID3D12Resource> queryRead,zero,read;
    ComPtr<ID3D12InfoQueue> info;
    Handle event;
    uint64_t value=0,freq=0;
    UINT n,words,dispatches;
    UINT64 bytes;
    std::vector<ComPtr<ID3D12Resource>> buffers;
    Recorded init,verify;
    std::array<std::vector<Recorded>,3> recordings;
    bool debug;
    Rig(UINT n_,UINT words_,UINT d_,bool dbg):n(n_),words(words_),dispatches(d_),bytes(UINT64(words_)*4),debug(dbg){
        if(debug){ComPtr<ID3D12Debug> dbgLayer;hr(D3D12GetDebugInterface(IID_PPV_ARGS(&dbgLayer)),"debug layer");dbgLayer->EnableDebugLayer();}
        ComPtr<IDXGIFactory6> factory;
        hr(CreateDXGIFactory2(0,IID_PPV_ARGS(&factory)),"factory");
        for(UINT i=0;;++i){
            ComPtr<IDXGIAdapter1> a;
            HRESULT h=factory->EnumAdapterByGpuPreference(i,DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,IID_PPV_ARGS(&a));
            if(h==DXGI_ERROR_NOT_FOUND)break;
            hr(h,"enumerate");
            DXGI_ADAPTER_DESC1 desc{};hr(a->GetDesc1(&desc),"adapter desc");
            if(desc.VendorId!=0x1002||(desc.Flags&DXGI_ADAPTER_FLAG_SOFTWARE))continue;
            ComPtr<ID3D12Device> d;
            if(SUCCEEDED(D3D12CreateDevice(a.Get(),D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(&d)))){adapter=a;device=d;std::wcerr<<L"Adapter: "<<desc.Description<<L" LUID "<<desc.AdapterLuid.HighPart<<L":"<<desc.AdapterLuid.LowPart<<L"\n";break;}
        }
        need(device.Get()!=nullptr,"AMD hardware adapter unavailable; no WARP fallback");
        if(debug)hr(device.As(&info),"debug info queue");
        D3D12_FEATURE_DATA_D3D12_OPTIONS12 cap{};
        hr(device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS12,&cap,sizeof(cap)),"OPTIONS12");
        need(cap.EnhancedBarriersSupported!=FALSE,"enhanced barriers unsupported");
        D3D12_COMMAND_QUEUE_DESC q{};q.Type=D3D12_COMMAND_LIST_TYPE_DIRECT;
        hr(device->CreateCommandQueue(&q,IID_PPV_ARGS(&queue)),"queue");
        hr(queue->GetTimestampFrequency(&freq),"GPU timestamp frequency");need(freq>0,"zero frequency");
        hr(device->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)),"fence");
        D3D12_ROOT_PARAMETER param{};param.ParameterType=D3D12_ROOT_PARAMETER_TYPE_UAV;param.Descriptor.ShaderRegister=0;param.ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
        D3D12_ROOT_SIGNATURE_DESC rd{};rd.NumParameters=1;rd.pParameters=&param;
        ComPtr<ID3DBlob> blob,errors;
        hr(D3D12SerializeRootSignature(&rd,D3D_ROOT_SIGNATURE_VERSION_1,&blob,&errors),"serialize root");
        hr(device->CreateRootSignature(0,blob->GetBufferPointer(),blob->GetBufferSize(),IID_PPV_ARGS(&root)),"root");
        static const char shader[]="RWByteAddressBuffer data : register(u0); [numthreads(64,1,1)] void main(uint3 id:SV_DispatchThreadID){uint at=id.x*4; data.Store(at,data.Load(at)+1);}";
        ComPtr<ID3DBlob> code;
        HRESULT ch=D3DCompile(shader,sizeof(shader)-1,nullptr,nullptr,nullptr,"main","cs_5_1",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&code,&errors);
        if(FAILED(ch)&&errors)std::cerr.write(static_cast<const char*>(errors->GetBufferPointer()),errors->GetBufferSize());
        hr(ch,"compile shader");
        D3D12_COMPUTE_PIPELINE_STATE_DESC pd{};pd.pRootSignature=root.Get();pd.CS={code->GetBufferPointer(),code->GetBufferSize()};
        hr(device->CreateComputePipelineState(&pd,IID_PPV_ARGS(&pso)),"PSO");
        D3D12_QUERY_HEAP_DESC qd{};qd.Count=2;qd.Type=D3D12_QUERY_HEAP_TYPE_TIMESTAMP;
        hr(device->CreateQueryHeap(&qd,IID_PPV_ARGS(&queries)),"queries");
        queryRead=make(16,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
        zero=make(bytes,D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ);
        read=make(bytes*n,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
        void* z=nullptr;D3D12_RANGE none{0,0};hr(zero->Map(0,&none,&z),"zero map");std::memset(z,0,static_cast<size_t>(bytes));D3D12_RANGE zr{0,static_cast<SIZE_T>(bytes)};zero->Unmap(0,&zr);
        for(UINT i=0;i<n;++i)buffers.push_back(make(bytes,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_COMMON,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS));
        init=open();verify=open();
        for(UINT i=0;i<n;++i){
            init.list->CopyBufferRegion(buffers[i].Get(),0,zero.Get(),0,bytes);
            verify.list->CopyBufferRegion(read.Get(),bytes*i,buffers[i].Get(),0,bytes);
        }
        hr(init.list->Close(),"close init");hr(verify.list->Close(),"close verify");
        for(unsigned mode=0;mode<3;++mode){
            for(UINT i=0;i<n;++i){
                Recorded r=open();
                r.list->SetPipelineState(pso.Get());r.list->SetComputeRootSignature(root.Get());r.list->SetComputeRootUnorderedAccessView(0,buffers[i]->GetGPUVirtualAddress());
                if(i==0)r.list->EndQuery(queries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0);
                for(UINT j=0;j<dispatches;++j){
                    r.list->Dispatch(words/64,1,1);
                    if(j+1<dispatches)barrier(r.list.Get(),buffers[i].Get(),static_cast<Scope>(mode));
                }
                if(i==n-1){r.list->EndQuery(queries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,1);r.list->ResolveQueryData(queries.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0,2,queryRead.Get(),0);}
                hr(r.list->Close(),"close trial");recordings[mode].push_back(std::move(r));
            }
        }
        checkDebug();
    }
    ComPtr<ID3D12Resource> make(UINT64 size,D3D12_HEAP_TYPE type,D3D12_RESOURCE_STATES state,D3D12_RESOURCE_FLAGS flags=D3D12_RESOURCE_FLAG_NONE){
        D3D12_HEAP_PROPERTIES h{};h.Type=type;h.CreationNodeMask=1;h.VisibleNodeMask=1;
        D3D12_RESOURCE_DESC d{};d.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;d.Width=size;d.Height=1;d.DepthOrArraySize=1;d.MipLevels=1;d.SampleDesc.Count=1;d.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;d.Flags=flags;
        ComPtr<ID3D12Resource> r;hr(device->CreateCommittedResource(&h,D3D12_HEAP_FLAG_NONE,&d,state,nullptr,IID_PPV_ARGS(&r)),"resource");return r;
    }
    Recorded open(){
        Recorded r;hr(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&r.allocator)),"allocator");
        hr(device->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,r.allocator.Get(),nullptr,IID_PPV_ARGS(&r.list)),"list7");return r;
    }
    static void barrier(ID3D12GraphicsCommandList7* list,ID3D12Resource* resource,Scope mode){
        D3D12_BARRIER_GROUP g{};g.NumBarriers=1;
        if(mode==Scope::UavBuffer){
            D3D12_BUFFER_BARRIER b{};b.SyncBefore=b.SyncAfter=D3D12_BARRIER_SYNC_COMPUTE_SHADING;b.AccessBefore=b.AccessAfter=D3D12_BARRIER_ACCESS_UNORDERED_ACCESS;b.pResource=resource;b.Offset=0;b.Size=UINT64_MAX;
            g.Type=D3D12_BARRIER_TYPE_BUFFER;g.pBufferBarriers=&b;list->Barrier(1,&g);
        }else{
            D3D12_GLOBAL_BARRIER b{};b.SyncBefore=b.SyncAfter=D3D12_BARRIER_SYNC_COMPUTE_SHADING;
            b.AccessBefore=b.AccessAfter=mode==Scope::CommonGlobal?D3D12_BARRIER_ACCESS_COMMON:D3D12_BARRIER_ACCESS_UNORDERED_ACCESS;
            g.Type=D3D12_BARRIER_TYPE_GLOBAL;g.pGlobalBarriers=&b;list->Barrier(1,&g);
        }
    }
    void wait(){
        ++value;hr(queue->Signal(fence.Get(),value),"signal");
        if(fence->GetCompletedValue()<value){hr(fence->SetEventOnCompletion(value,event.h),"fence event");need(WaitForSingleObject(event.h,30000)==WAIT_OBJECT_0,"GPU completion timeout");}
        hr(device->GetDeviceRemovedReason(),"device removal");need(fence->GetCompletedValue()>=value&&fence->GetCompletedValue()!=UINT64_MAX,"fence not complete");
    }
    void single(Recorded& r){ID3D12CommandList* l=r.list.Get();queue->ExecuteCommandLists(1,&l);wait();}
    void checkDebug(){
        if(!info)return;
        const UINT64 count=info->GetNumStoredMessages();
        for(UINT64 i=0;i<count;++i){SIZE_T size=0;hr(info->GetMessage(i,nullptr,&size),"debug size");std::vector<unsigned char> data(size);auto* m=reinterpret_cast<D3D12_MESSAGE*>(data.data());hr(info->GetMessage(i,m,&size),"debug message");
            if(m->Severity==D3D12_MESSAGE_SEVERITY_ERROR||m->Severity==D3D12_MESSAGE_SEVERITY_CORRUPTION)throw std::runtime_error(std::string("D3D12 debug error: ")+m->pDescription);
        }
        info->ClearStoredMessages();
    }
    void validate(){
        single(verify);void* ptr=nullptr;D3D12_RANGE range{0,static_cast<SIZE_T>(bytes*n)};hr(read->Map(0,&range,&ptr),"validation map");
        auto* p=static_cast<const uint32_t*>(ptr);bool good=true;for(UINT64 i=0;i<UINT64(words)*n;++i)if(p[i]!=dispatches){std::cerr<<"mismatch word "<<i<<": "<<p[i]<<" expected "<<dispatches<<"\n";good=false;break;}
        D3D12_RANGE none{0,0};read->Unmap(0,&none);need(good,"output mismatch");checkDebug();
    }
    void trial(unsigned mode,UINT group,int trial,bool emit){
        single(init);
        std::vector<ID3D12CommandList*> ptrs;ptrs.reserve(n);for(auto& l:recordings[mode])ptrs.push_back(l.list.Get());
        const auto a=qpc();for(UINT i=0;i<n;i+=group){const UINT count=std::min(group,n-i);queue->ExecuteCommandLists(count,ptrs.data()+i);}
        const auto b=qpc();wait();const auto c=qpc();
        void* raw=nullptr;D3D12_RANGE range{0,16};hr(queryRead->Map(0,&range,&raw),"query map");uint64_t times[2];std::memcpy(times,raw,16);D3D12_RANGE none{0,0};queryRead->Unmap(0,&none);need(times[1]>=times[0],"timestamp order");
        const double gpu=double(times[1]-times[0])*1e6/double(freq);
        validate();
        if(emit)std::cout<<label(static_cast<Scope>(mode))<<","<<group<<","<<trial<<","<<n<<","<<words<<","<<dispatches<<","<<(n+group-1)/group<<","<<std::fixed<<std::setprecision(3)<<elapsed(a,b)<<","<<elapsed(a,c)<<","<<gpu<<","<<(debug?1:0)<<",1\n";
    }
};
static UINT bounded(const char* s,UINT lo,UINT hi){size_t at=0;auto v=std::stoul(s,&at);need(s[at]=='\0'&&v>=lo&&v<=hi,"argument out of range");return static_cast<UINT>(v);}
int main(int argc,char** argv){
    try{
        need(argc==1||argc==5||argc==6,"usage: native_probe [lists words dispatches repetitions [debug]]");
        const UINT n=argc>=5?bounded(argv[1],8,256):64,words=argc>=5?bounded(argv[2],256,262144):16384,dispatches=argc>=5?bounded(argv[3],2,32):8,reps=argc>=5?bounded(argv[4],3,30):7;
        need(words%64==0,"words must be a multiple of 64");need(UINT64(n)*words*4<=128ull*1024*1024,"allocation bound");
        const bool debug=argc==6&&std::string(argv[5])=="debug";need(argc!=6||debug,"unknown mode");
        Rig r(n,words,dispatches,debug);
        std::vector<std::pair<unsigned,UINT>> variants;for(unsigned m=0;m<3;++m)for(UINT group: {1u,8u,n})if(std::find(variants.begin(),variants.end(),std::make_pair(m,group))==variants.end())variants.emplace_back(m,group);
        for(const auto& v:variants)r.trial(v.first,v.second,-1,false);
        std::cout<<"scope,group,trial,lists,words_per_list,dispatches_per_list,execute_calls,cpu_submit_us,wall_us,gpu_scope_us,debug,verified\n";
        for(UINT rep=0;rep<reps;++rep)for(size_t j=0;j<variants.size();++j){const auto& v=variants[(j+rep)%variants.size()];r.trial(v.first,v.second,static_cast<int>(rep),true);}
        return 0;
    }catch(const std::exception& e){std::cerr<<"R7 probe failed: "<<e.what()<<"\n";return 1;}
}
