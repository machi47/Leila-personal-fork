"use strict";
// Lane 01 isolated executable ownership reference. Not engine code.
const HASH="b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const TABLE=[
  {
    "id": 1,
    "name": "frame_gpuqueue_enqueue_lists",
    "rva": 2769616,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 2,
    "name": "frame_gpuqueue_enqueue_batch",
    "rva": 6321456,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 3,
    "name": "frame_gpuqueue_discard_batch_items_q",
    "rva": 2056496,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 4,
    "name": "gctx_kick_q",
    "rva": 357120,
    "entry": [
      65,
      87,
      65,
      86,
      86
    ],
    "ripRelative": []
  },
  {
    "id": 5,
    "name": "gctx_end_phase_submit",
    "rva": 395136,
    "entry": [
      86,
      83,
      72,
      131,
      236,
      40
    ],
    "ripRelative": []
  },
  {
    "id": 6,
    "name": "cctx_kick_async_q",
    "rva": 607328,
    "entry": [
      65,
      87,
      65,
      86,
      86
    ],
    "ripRelative": []
  },
  {
    "id": 7,
    "name": "frameheap_flip",
    "rva": 40338608,
    "entry": [
      15,
      182,
      5,
      77,
      94,
      19,
      5
    ],
    "ripRelative": [
      3
    ]
  },
  {
    "id": 8,
    "name": "xmem_cache_writeback_range",
    "rva": 82097776,
    "entry": [
      72,
      141,
      68,
      10,
      255
    ],
    "ripRelative": []
  },
  {
    "id": 9,
    "name": "gbuf_material_cb_instances_create_q",
    "rva": 83453600,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 10,
    "name": "gbuf_material_set_cb_param_q",
    "rva": 83454096,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 11,
    "name": "gbuf_material_copy_param_q",
    "rva": 19400896,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      84
    ],
    "ripRelative": []
  },
  {
    "id": 12,
    "name": "gbuf_material_set_texture_index_q",
    "rva": 83257776,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      84
    ],
    "ripRelative": []
  },
  {
    "id": 13,
    "name": "gbuf_material_rebuild_texture_indices_q",
    "rva": 38381456,
    "entry": [
      85,
      65,
      87,
      65,
      86
    ],
    "ripRelative": []
  },
  {
    "id": 14,
    "name": "gbuf_material_bind_instances_q",
    "rva": 81431504,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 15,
    "name": "gpupool_record48_rebuild_q",
    "rva": 83097152,
    "entry": [
      65,
      86,
      86,
      87,
      83
    ],
    "ripRelative": []
  },
  {
    "id": 16,
    "name": "drawpacket_build",
    "rva": 56245120,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  },
  {
    "id": 17,
    "name": "frameheap_view_finish_fill_items",
    "rva": 202896,
    "entry": [
      65,
      87,
      65,
      86,
      65,
      85
    ],
    "ripRelative": []
  }
];
function checkedGuard(hash, observed) {
  return hash===HASH && observed.length===TABLE.length && TABLE.every((p,i)=>{
    const x=observed[i];return x.id===p.id&&x.rva===p.rva&&x.relocated===true&&x.entry.length===p.entry.length&&p.entry.every((b,j)=>b===x.entry[j]);
  });
}
class Feed {
  constructor(slotBytes, slotCount, maxOwners=16,maxClaims=32) {
    if(!Number.isSafeInteger(slotBytes)||!Number.isSafeInteger(slotCount)||slotBytes<1||slotCount<1||slotBytes*slotCount>64*1024*1024)throw Error("invalid arena");
    this.slotBytes=slotBytes;this.slots=Array.from({length:slotCount},()=>({owner:null}));this.bytes=new Uint8Array(slotBytes*slotCount);
    this.head=0;this.used=0;this.flight=null;this.state="off";this.seq=0;this.maps=new Map();this.maxOwners=maxOwners;this.maxClaims=maxClaims;this.claims=new Map();this.claimId=0;
    this.sent={copy:0,graphics:0,compute:0};this.done={copy:0,graphics:0,compute:0};
    this.stats={arenaAllocations:1,metadataSlots:slotCount,snapshotBytes:0,copyBytes:0,peakSlots:0,copySubmissions:0,readerBlocks:0,claimBlocks:0};
  }
  fault(reason){this.state="fault";this.reason=reason;return "fault";}
  start(hash,observed){if(this.state!=="off")return "refused";if(!checkedGuard(hash,observed))return "baseline";this.state="initializing";return "initializing";}
  mapping(id,gen,heap,size){
    if(!["initializing","active"].includes(this.state)||!Number.isSafeInteger(id)||!Number.isSafeInteger(gen)||gen<1||!Number.isSafeInteger(size)||size<1||size>64*1024*1024||this.maps.has(id)||this.maps.size>=this.maxOwners)return null;
    const o={id,gen,heap,size,bytes:new Uint8Array(size),announced:0,visible:0,initialized:false,readers:{graphics:0,compute:0}};
    this.maps.set(id,o);return {id,gen};
  }
  resolve(t){const o=t&&this.maps.get(t.id);return o&&o.gen===t.gen?o:null;}
  publish(t,offset,source,origin="producer"){
    if(!["initializing","active"].includes(this.state))return this.state==="fault"?"fault":"baseline";
    const o=this.resolve(t);if(!o)return this.fault("stale mapping");
    if(o.heap===4)return "baseline-gpu";
    if(o.heap===5&&!["view_finished","initial","layer"].includes(origin))return this.fault("heap5 publication not proved");
    if(!(source instanceof Uint8Array)||!Number.isSafeInteger(offset)||offset<0||offset>o.size||source.length>o.size-offset)return this.fault("range");
    if(source.length===0)return "empty";
    if(!o.initialized&&(origin!=="initial"||offset!==0||source.length!==o.size))return this.fault("initial coverage");
    if(origin==="initial"&&o.initialized)return this.fault("duplicate initial");
    const n=Math.ceil(source.length/this.slotBytes);
    if(n>this.slots.length-this.used)return this.fault("staging full: no admission");
    if(this.seq>=Number.MAX_SAFE_INTEGER)return this.fault("sequence exhausted");
    const seq=++this.seq;
    for(let i=0;i<n;i++){
      const slot=(this.head+this.used+i)%this.slots.length, from=i*this.slotBytes,len=Math.min(this.slotBytes,source.length-from);
      this.bytes.set(source.subarray(from,from+len),slot*this.slotBytes);
      const p=this.slots[slot];p.owner=o;p.offset=offset+from;p.len=len;p.seq=seq;p.last=i===n-1;
    }
    this.used+=n;o.announced=seq;o.initialized=true;this.stats.snapshotBytes+=source.length;this.stats.peakSlots=Math.max(this.stats.peakSlots,this.used);return "owned";
  }
  activate(){if(this.state!=="initializing"||this.used||this.flight||[...this.maps.values()].some(o=>o.heap!==4&&!o.initialized))return "blocked";this.state="active";return "active";}
  submitCopy(fail=false){
    if(!["initializing","active"].includes(this.state))return this.state==="fault"?"fault":"baseline";
    if(this.flight||!this.used)return "idle";
    const first=this.slots[this.head],o=first.owner;
    if(this.done.graphics<o.readers.graphics||this.done.compute<o.readers.compute){this.stats.readerBlocks++;return "readers";}
    if([...this.claims.values()].some(c=>c.owner===o&&c.version<first.seq)){this.stats.claimBlocks++;return "claims";}
    let count=0;
    do {const p=this.slots[(this.head+count)%this.slots.length];if(p.owner!==o||p.seq!==first.seq)return this.fault("ring corruption");count++;if(p.last)break;}while(count<this.used);
    if(!this.slots[(this.head+count-1)%this.slots.length].last)return this.fault("truncated publication");
    this.flight={owner:o,version:first.seq,count,fence:null};
    if(fail)return this.fault("copy signal failed; owners retained");
    this.flight.fence=++this.sent.copy;this.stats.copySubmissions++;return this.flight.fence;
  }
  completeCopy(fence){
    if(this.state==="fault")return "fault";
    if(!this.flight||this.flight.fence!==fence||fence<=this.done.copy)return this.fault("wrong copy completion");
    const f=this.flight;
    for(let i=0;i<f.count;i++){
      const slot=(this.head+i)%this.slots.length,p=this.slots[slot];
      p.owner.bytes.set(this.bytes.subarray(slot*this.slotBytes,slot*this.slotBytes+p.len),p.offset);
      this.stats.copyBytes+=p.len;p.owner=null;
    }
    f.owner.visible=f.version;this.head=(this.head+f.count)%this.slots.length;this.used-=f.count;this.done.copy=fence;this.flight=null;return "complete";
  }
  record(t,queue){
    if(this.state!=="active"||!["graphics","compute"].includes(queue)||this.claims.size>=this.maxClaims)return null;
    const o=this.resolve(t);if(!o||o.heap===4||!o.initialized)return null;
    const c={owner:o,version:o.announced,queue};const id=++this.claimId;this.claims.set(id,c);return id;
  }
  submitConsumer(id,fail=false){
    if(this.state!=="active")return "blocked";
    const c=this.claims.get(id);if(!c)return "invalid";
    if(c.owner.visible!==c.version||this.flight?.owner===c.owner)return "copy-wait";
    if(fail)return this.fault("consumer signal failed");
    const q=c.queue, fence=++this.sent[q];c.owner.readers[q]=fence;this.claims.delete(id);return {queue:q,fence,version:c.version,bytes:Array.from(c.owner.bytes)};
  }
  completeReader(q,fence){
    if(this.state==="fault")return "fault";
    if(!["graphics","compute"].includes(q)||!Number.isSafeInteger(fence)||fence<this.done[q]||fence>this.sent[q])return this.fault("wrong reader completion");
    this.done[q]=fence;return "complete";
  }
  waitFailure(){return this.fault("wait failure; no guessed completion");}
  discard(id){return this.state!=="fault"&&this.claims.delete(id);}
  remap(t,nextGen){
    if(this.state!=="active")return "blocked";
    const o=this.resolve(t);
    if(!o||!Number.isSafeInteger(nextGen)||nextGen<=o.gen)return "refused";
    if(o.announced!==o.visible||this.flight?.owner===o||[...this.claims.values()].some(c=>c.owner===o)||this.done.graphics<o.readers.graphics||this.done.compute<o.readers.compute)return "busy";
    this.maps.delete(o.id);return this.mapping(o.id,nextGen,o.heap,o.size);
  }
  typed(t,offset,len,stride){
    const o=this.resolve(t);
    if(!o||!Number.isSafeInteger(offset)||!Number.isSafeInteger(len)||!Number.isSafeInteger(stride)||stride<=0||offset<0||len<=0||offset>o.size||len>o.size-offset||len%stride!==0)return "refused";
    if(o.heap===4||offset%stride!==0)return "baseline-exact-or-refuse";
    return {id:o.id,gen:o.gen,firstElement:offset/stride,count:len/stride};
  }
}
function run(){
  const results=[];const equal=(a,b)=>{if(JSON.stringify(a)!==JSON.stringify(b))throw Error(JSON.stringify({actual:a,expected:b}));};
  const test=(name,fn)=>{try{fn();results.push({name,pass:true});}catch(e){results.push({name,pass:false,error:String(e)});}};
  const observed=()=>TABLE.map(p=>({...p,entry:[...p.entry],relocated:true}));
  const newFeed=(slots=8,size=16,heap=1)=>{const f=new Feed(8,slots);equal(f.start(HASH,observed()),"initializing");const t=f.mapping(7,1,heap,size);if(heap!==4){equal(f.publish(t,0,new Uint8Array(size).fill(1),"initial"),"owned");const n=f.submitCopy();equal(f.completeCopy(n),"complete");}equal(f.activate(),"active");return [f,t];};
  const drain=f=>{while(f.used){const n=f.submitCopy();if(typeof n!=="number")throw Error("unexpected block "+n);equal(f.completeCopy(n),"complete");}};
  test("unknown executable identity",()=>{const f=new Feed(8,4);equal(f.start("not-the-title",observed()),"baseline");equal(f.state,"off");});
  test("every required entry guard is mandatory",()=>{for(let i=0;i<17;i++){const f=new Feed(8,4),o=observed();o[i].entry[0]^=1;equal(f.start(HASH,o),"baseline");}});
  test("partial placement and relocation failure",()=>{let f=new Feed(8,4);equal(f.start(HASH,observed().slice(0,16)),"baseline");const o=observed();o[6].relocated=false;equal(f.start(HASH,o),"baseline");});
  test("initial publication ordered with later writes before activation",()=>{const f=new Feed(8,8);f.start(HASH,observed());const t=f.mapping(1,1,1,16);f.publish(t,0,new Uint8Array(16).fill(1),"initial");f.publish(t,5,Uint8Array.of(9,9));equal(f.activate(),"blocked");drain(f);equal(f.activate(),"active");equal(Array.from(f.resolve(t).bytes.slice(4,8)),[1,9,9,1]);});
  test("owned snapshot independent of mutable title bytes",()=>{const [f,t]=newFeed();const src=Uint8Array.of(7,8,9);f.publish(t,3,src);src.fill(0);drain(f);equal(Array.from(f.resolve(t).bytes.slice(3,6)),[7,8,9]);});
  test("overlap preserves publication order and exact extent",()=>{const [f,t]=newFeed();f.publish(t,2,Uint8Array.of(2,2,2,2));f.publish(t,4,Uint8Array.of(3,3,3));drain(f);equal(Array.from(f.resolve(t).bytes.slice(1,8)),[1,2,2,3,3,3,1]);});
  test("heap4 exclusion and heap5 instance publication",()=>{const [g,u]=newFeed(8,16,4);equal(g.publish(u,0,Uint8Array.of(5)),"baseline-gpu");equal(g.used,0);const [f,t]=newFeed(8,16,5);equal(f.publish(t,4,Uint8Array.of(42,0,0,0),"view_finished"),"owned");drain(f);equal(f.resolve(t).bytes[4],42);});
  test("heap5 unknown publisher fails closed",()=>{const [f,t]=newFeed(8,16,5);equal(f.publish(t,0,Uint8Array.of(9)),"fault");equal(f.record(t,"graphics"),null);});
  test("layer writes through same physical identity and generation",()=>{const [f,t]=newFeed();const alias={...t};f.publish(alias,0,Uint8Array.of(8),"layer");drain(f);equal(f.resolve(t).bytes[0],8);});
  test("staging wraps only after observed copy completion",()=>{const [f,t]=newFeed(3,16);f.publish(t,0,new Uint8Array(16).fill(3));const n=f.submitCopy();equal(f.used,2);f.publish(t,15,Uint8Array.of(4));equal(f.used,3);equal(f.submitCopy(),"idle");f.completeCopy(n);equal(f.used,1);drain(f);equal(f.resolve(t).bytes[15],4);equal(f.stats.peakSlots,3);});
  test("allocation failure cannot admit consumer or discard prefix",()=>{const [f,t]=newFeed(3,16);f.publish(t,0,new Uint8Array(16).fill(2));const before=f.bytes.slice();equal(f.publish(t,0,new Uint8Array(16).fill(3)),"fault");equal(f.used,2);equal(Array.from(f.bytes),Array.from(before));equal(f.record(t,"graphics"),null);});
  test("uncertain copy signal retains upload and owner",()=>{const [f,t]=newFeed();f.publish(t,0,Uint8Array.of(2));equal(f.submitCopy(true),"fault");equal(f.used,1);equal(f.flight.owner,f.resolve(t));equal(f.completeCopy(2),"fault");});
  test("wrong completion cannot retire copy",()=>{const [f,t]=newFeed();f.publish(t,0,Uint8Array.of(3));const n=f.submitCopy();equal(f.completeCopy(n+1),"fault");equal(f.used,1);});
  test("wait failure cannot retire in-flight owner",()=>{const [f,t]=newFeed();f.publish(t,0,Uint8Array.of(3));f.submitCopy();f.waitFailure();equal(f.used,1);equal(f.remap(t,2),"blocked");});
  test("consumer waits for its exact copy epoch",()=>{const [f,t]=newFeed();f.publish(t,0,Uint8Array.of(2));const c=f.record(t,"compute");equal(f.submitConsumer(c),"copy-wait");const n=f.submitCopy();equal(f.submitConsumer(c),"copy-wait");f.completeCopy(n);equal(f.submitConsumer(c).bytes[0],2);});
  test("recorded earlier consumer prevents later version overwrite",()=>{const [f,t]=newFeed();const c=f.record(t,"graphics");f.publish(t,0,Uint8Array.of(9));equal(f.submitCopy(),"claims");const g=f.submitConsumer(c);equal(g.bytes[0],1);equal(f.submitCopy(),"readers");f.completeReader("graphics",g.fence);drain(f);equal(f.resolve(t).bytes[0],9);});
  test("graphics and compute independently retain prior bytes",()=>{const [f,t]=newFeed();const g=f.submitConsumer(f.record(t,"graphics"));const c=f.submitConsumer(f.record(t,"compute"));f.publish(t,0,Uint8Array.of(4));equal(f.submitCopy(),"readers");f.completeReader("graphics",g.fence);equal(f.submitCopy(),"readers");f.completeReader("compute",c.fence);drain(f);equal(f.resolve(t).bytes[0],4);});
  test("discard affects only unsubmitted claim",()=>{const [f,t]=newFeed();const g=f.submitConsumer(f.record(t,"graphics"));const c=f.record(t,"compute");equal(f.discard(c),true);f.publish(t,0,Uint8Array.of(4));equal(f.submitCopy(),"readers");f.completeReader("graphics",g.fence);drain(f);});
  test("remap and generation reuse require all readers and staged copies retired",()=>{const [f,t]=newFeed();const g=f.submitConsumer(f.record(t,"graphics"));equal(f.remap(t,2),"busy");f.completeReader("graphics",g.fence);const n=f.remap(t,2);equal(n.gen,2);equal(f.resolve(t),null);equal(f.publish(n,0,new Uint8Array(16).fill(2),"initial"),"owned");drain(f);equal(f.publish(t,0,Uint8Array.of(7)),"fault");});
  test("12-byte typed views: direct only on grid; no placed alias",()=>{const [f,t]=newFeed(8,48);equal(f.typed(t,0,12,12).firstElement,0);equal(f.typed(t,4,12,12),"baseline-exact-or-refuse");equal(f.typed(t,8,12,12),"baseline-exact-or-refuse");equal(f.typed(t,12,12,12).firstElement,1);equal(f.typed(t,40,12,12),"refused");});
  test("multi-frame differential with cutscene-like remaps and overlapping publications",()=>{const f=new Feed(8,32);f.start(HASH,observed());let t=f.mapping(1,1,1,64);let expected=new Uint8Array(64);f.publish(t,0,expected,"initial");drain(f);f.activate();let x=0x371987;const rnd=()=>{x=(Math.imul(x,1664525)+1013904223)>>>0;return x;};for(let frame=0;frame<128;frame++){if(frame%16===0&&frame!==0){t=f.remap(t,t.gen+1);expected=new Uint8Array(64).fill(frame);f.publish(t,0,expected,"initial");drain(f);}for(let w=0;w<5;w++){const off=rnd()%57,len=1+rnd()%8,src=new Uint8Array(len);for(let i=0;i<len;i++)src[i]=rnd()&255;expected.set(src,off);f.publish(t,off,src);src.fill(0);}drain(f);const q=frame%2?"graphics":"compute",c=f.submitConsumer(f.record(t,q));equal(c.bytes,Array.from(expected));f.completeReader(q,c.fence);}equal(f.state,"active");});
  const size=16384,frames=256,changed=32;
  const f=new Feed(4096,8);f.start(HASH,observed());const t=f.mapping(1,1,1,size),cpu=new Uint8Array(size),baseline=new Uint8Array(size);f.publish(t,0,cpu,"initial");drain(f);f.activate();
  const before={...f.stats};let scanned=0,baselineCopied=0;let parity=true;
  for(let i=0;i<frames;i++){const off=(i*97)%(size-changed+1);cpu.fill(i%255+1,off,off+changed);const snapshot=cpu.subarray(off,off+changed);f.publish(t,off,snapshot);drain(f);for(let j=0;j<size;j++){scanned++;if(cpu[j]!==baseline[j]){baseline[j]=cpu[j];baselineCopied++;}if(f.resolve(t).bytes[j]!==baseline[j])parity=false;}}
  test("sparse workload differential parity",()=>equal(parity,true));
  return {scope:"Executable single-threaded reference with actual owned bytes, deliberately conservative CPU-observed completion and static mapping model; not Rust/D3D12, not production measurements.",tests:results,passed:results.filter(x=>x.pass).length,failed:results.filter(x=>!x.pass).length,workload:{size,frames,bytesPerPublication:changed,baselineFullScanBytes:scanned,baselineChangedBytes:baselineCopied,referenceSnapshotBytes:f.stats.snapshotBytes-before.snapshotBytes,referenceCopyBytes:f.stats.copyBytes-before.copyBytes,referenceCopySubmissions:f.stats.copySubmissions-before.copySubmissions,arenaBytes:f.bytes.length,arenaAllocations:f.stats.arenaAllocations,metadataSlots:f.stats.metadataSlots,peakSlotsIncludingInitialization:f.stats.peakSlots,parity}};
}
if(require.main===module){const r=run();console.log(JSON.stringify(r,null,2));if(r.failed)process.exitCode=1;}
module.exports={Feed,checkedGuard,run};
