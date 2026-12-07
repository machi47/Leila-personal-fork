"use strict";
// Small deterministic abstract ownership machine. Not a GTA VI decoder or production runtime.
function simulate(trace, policy="safe") {
  const files=new Map(),requests=new Map(),maps=new Map(),memory=new Map(),seen=new Map(),snapshots=new Map(),gpu=new Map(),fences=new Map(),batches=new Map(),asyncs=new Map(),cache=new Map(),queue=[];
  let reserved=0,peak=0,bypass=0,reads=0,decodes=0,notices=[],observations=[],serial=0,firstError=null;
  const fail=(code)=>{throw new Error(code)};
  const require=(v,code)=>{if(!v)fail(code)};
  const lookup=(m,k,c)=>{require(m.has(k),c);return m.get(k)};
  const req=id=>lookup(requests,id,"unknown_request");
  const pkey=(v)=>lookup(maps,v,"unmapped_page");
  const visible=v=>lookup(memory,pkey(v),"uninitialized_page");
  const publish=(v,bytes)=>{const k=pkey(v);memory.set(k,bytes);for(const [alias,p] of maps)if(p===k)seen.set(alias,bytes);};
  const release=r=>{require(r.owner,"double_release");require(!r.kernel,"kernel_owner_freed");r.owner=false;reserved-=r.size;};
  const finish=(r,error)=>{require(!r.terminal,"double_terminal");r.terminal=true;r.error=error||null;release(r);};
  for(const e of trace){
    require(++serial<=1000,"trace_bound");
    const [op,a,b,c,d]=e;
    switch(op){
      case "file": files.set(a,{gen:b,bytes:c});break;
      case "map": maps.set(a,b);if(memory.has(b))seen.set(a,memory.get(b));else seen.delete(a);break;
      case "seed": publish(a,b);break;
      case "enqueue":{
        require(!requests.has(a),"request_reuse");
        const f=lookup(files,b,"unknown_file");require(c>0&&c<=16,"request_bound");
        const r={id:a,file:b,gen:f.gen,source:f.bytes,size:c,tag:d,owner:true,kernel:false,terminal:false,stage:"pending",target:null};
        requests.set(a,r);queue.push(r);reserved+=c;peak=Math.max(peak,reserved);break;
      }
      case "start": {const r=req(a);require(r.stage==="pending"&&!r.terminal,"bad_start");r.stage="io";r.kernel=true;reads++;break;}
      case "cancel": for(const r of requests.values())if(!r.terminal&&(r.tag&a)===b){if(r.stage==="pending")finish(r,null);else if(r.stage==="io"&&policy==="cancel_frees"){r.kernel=false;finish(r,null);}else r.cancel=true;}break;
      case "complete": {
        const r=req(a);require(r.owner&&r.kernel,"late_io_without_owner");r.kernel=false;
        if(b==="aborted"){finish(r,null);break;}
        if(b==="error"){finish(r,"io");break;}
        const f=lookup(files,r.file,"unknown_file");
        const bytes=policy==="file_handle_only"?f.bytes:r.source;
        if(b==="short"){r.input=bytes.slice(0,1);r.stage="short";if(policy==="decode_partial")r.stage="source";break;}
        r.input=bytes;r.stage="source";break;
      }
      case "decode": {
        const r=req(a);require(r.stage==="source","incomplete_source");
        const k=policy==="file_handle_only"?r.file:JSON.stringify([r.file,r.gen,r.input,b]);
        if(cache.has(k))r.output=cache.get(k);else{decodes++;r.output=r.input.split("").reverse().join("")+b;cache.set(k,r.output);}
        r.stage="decoded";break;
      }
      case "land": {
        const r=req(a);require(r.stage==="decoded"||r.stage==="landed","not_decoded");
        const key=pkey(b);
        if(policy==="stale_remap"&&r.target!==null){memory.set(r.target,r.output);}
        else {publish(b,r.output);r.target=key;}
        r.stage="landed";break;
      }
      case "finish": {const r=req(a);require(r.stage==="landed"||r.stage==="short","not_published");finish(r,r.stage==="short"?"short":null);break;}
      case "notify": {
        const prior=queue.filter(x=>x.id<=a);
        if(policy!=="early_notify")require(prior.every(r=>r.terminal),"early_notification");
        else require(prior.every(r=>r.stage!=="pending"&&r.stage!=="io"),"early_notification");
        firstError=prior.find(r=>r.error)?.error??null;notices.push([a,firstError]);break;
      }
      case "check_cpu": require(visible(a)===b,"wrong_cpu_bytes");observations.push(["cpu",a,b]);break;
      case "check_alias": require(seen.get(a)===b,"wrong_alias_bytes");observations.push(["alias",a,b]);break;
      case "snapshot": snapshots.set(a,{page:pkey(b),bytes:visible(b),view:b,owner:true,fence:null});break;
      case "bind": {
        const s=lookup(snapshots,b,"missing_snapshot");
        require(s.owner,"dead_snapshot");
        batches.set(a,{s,discarded:false,submitted:false});break;
      }
      case "discard": lookup(batches,a,"unknown_batch").discarded=true;break;
      case "submit": {
        const x=lookup(batches,a,"unknown_batch");
        require(!x.discarded||policy==="submit_discarded","discarded_batch");
        require(!x.submitted,"double_submit");
        require(x.s.page===pkey(x.s.view)||policy==="stale_snapshot","stale_mapping");
        // A late mutation must be resolved to a new immutable version before submit.
        require(x.s.bytes===visible(x.s.view)||policy==="stale_snapshot","late_cpu_mutation");
        x.submitted=true;x.s.fence=[b,c];gpu.set(a,x.s.bytes);break;
      }
      case "gpu_check": require(gpu.get(a)===b,"wrong_gpu_bytes");observations.push(["gpu",a,b]);break;
      case "fence": require(b>=(fences.get(a)||0),"fence_regression");fences.set(a,b);break;
      case "retire": {
        const s=lookup(snapshots,a,"unknown_snapshot");require(s.owner,"double_retire");
        if(s.fence){const [q,v]=s.fence;require((fences.get(q)||0)>=v||policy==="wrong_fence","premature_retire");}
        s.owner=false;break;
      }
      case "gpu_write": gpu.set(a,b);break;
      case "readback": {
        require((fences.get(c)||0)>=d||policy==="wrong_fence","gpu_read_before_fence");
        publish(b,lookup(gpu,a,"missing_gpu_bytes"));break;
      }
      case "fit":
        // e = fit, held, budget, winner-size, small-size; old fitting policy can bypass forever.
        if(a+c<=b||a===0)bypass=0;else if(a+d<=b&&(bypass<4||policy==="unbounded_bypass"))bypass++;
        require(bypass<=4,"large_starvation");break;
      case "async_begin": require(!asyncs.has(a),"double_begin");asyncs.set(a,{gen:b,result:null,claimed:false});break;
      case "async_complete": {let x=lookup(asyncs,a,"missing_async");if(x.gen===b||policy==="address_only_async")x.result=c;break;}
      case "async_claim": {let x=lookup(asyncs,a,"missing_async");require(x.gen===b&&x.result!==null&&!x.claimed,"invalid_claim");require(x.result===c,"stale_async_bytes");x.claimed=true;break;}
      case "async_release": {let x=lookup(asyncs,a,"missing_async");if(x.gen===b||policy==="address_only_async")asyncs.delete(a);break;}
      case "assert_no_batch": require(!gpu.has(a),"discarded_gpu_work");break;
      case "assert_owner": require(req(a).owner===b,"owner_state");break;
      case "assert_async": require(asyncs.get(a)?.gen===b,"async_generation");break;
      case "assert_notices": require(JSON.stringify(notices)===JSON.stringify(a),"notification_order");break;
      case "assert_counts": require(reads===a&&decodes===b&&reserved===c,"work_counts");break;
      default:fail("unknown_operation");
    }
    require(reserved>=0&&reserved<=128,"reservation_bound");
  }
  return {reads,decodes,reserved,peak,notices,observations,bypass};
}
function checkFixture(f){
  let good=null,goodError=null,badError=null;
  try{good=simulate(f.good)}catch(e){goodError=e.message}
  try{simulate(f.bad,f.policy)}catch(e){badError=e.message}
  return {id:f.id,good,goodError,badError,expected:f.violation,pass:goodError===null&&badError===f.violation};
}
if (typeof module !== "undefined") module.exports={simulate,checkFixture};
if (typeof require !== "undefined" && require.main === module) {
  const fs=require("node:fs"),path=require("node:path");
  const dir=path.join(__dirname,"fixtures");
  const files=fs.readdirSync(dir).filter(x=>x.endsWith(".json")).sort();
  if(files.length!==16) throw new Error("fixture count");
  const checks=files.map(f=>checkFixture(JSON.parse(fs.readFileSync(path.join(dir,f),"utf8"))));
  const result={count:checks.length,passed:checks.filter(x=>x.pass).length,failed:checks.filter(x=>!x.pass).length,checks};
  console.log(JSON.stringify(result,null,2));
  if(result.failed) process.exitCode=1;
}
