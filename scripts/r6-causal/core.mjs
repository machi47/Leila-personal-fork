// Standalone analysis and conservative admission oracle; no runtime or GPU access.
function requireThat(condition, message) { if(!condition) throw new Error(message); }

function number(x, name) { requireThat(typeof x==="number" && Number.isFinite(x) && x>=0 && x<=Number.MAX_SAFE_INTEGER, `Invalid ${name}`); return x; }

function string(x, name) { requireThat(typeof x==="string" && x.trim().length>0, `Invalid ${name}`); return x; }

function sum(xs) { return xs.reduce((a,b)=>a+b,0); }

function quantile(xs,p) { if(!xs.length) return null; const s=[...xs].sort((a,b)=>a-b); const i=(s.length-1)*p, j=Math.floor(i); return s[j]+(s[Math.min(j+1,s.length-1)]-s[j])*(i-j); }

function union(intervals, start, end) {
  requireThat(Number.isFinite(start)&&Number.isFinite(end)&&end>=start,"Invalid interval window");
  const sorted=intervals.map(([a,b])=>[Math.max(a,start),Math.min(b,end)]).filter(([a,b])=>a<b).sort((a,b)=>a[0]-b[0]||a[1]-b[1]);
  const merged=[];
  for(const [a,b] of sorted) { const last=merged[merged.length-1]; if(last&&a<=last[1])last[1]=Math.max(last[1],b);else merged.push([a,b]); }
  return {us:sum(merged.map(([a,b])=>b-a)),merged};
}

function timelineReport(doc, options={}) {
  requireThat(doc&&Array.isArray(doc.traceEvents),"Expected Leila Chrome traceEvents");
  const events=doc.traceEvents.filter(e=>e.pid===1);
  const markers=events.filter(e=>e.ph==="i"&&e.name==="a frame ends").map(e=>number(e.ts,"frame timestamp")).sort((a,b)=>a-b);
  requireThat(markers.length>=2,"At least two complete frame markers required");
  requireThat(markers.every((v,i)=>!i||v>markers[i-1]),"Duplicate/non-increasing frame markers");
  const start=markers[0], end=markers[markers.length-1];
  const span=end-start;
  const frames=markers.slice(1).map((v,i)=>v-markers[i]);
  const interval=e=>{const a=number(e.ts,"event timestamp"), d=number(e.dur,"event duration");requireThat(a+d<=Number.MAX_SAFE_INTEGER,"Timestamp overflow");return [a,a+d];};
  const sends=new Map(), gpu=new Map(), waits=new Map();
  const add=(map,key,value)=>{let a=map.get(key);if(!a){a=[];map.set(key,a);}a.push(value);};
  const identity=x=>{if(typeof x==="number"&&Number.isSafeInteger(x)&&x>=0)return String(x);if(typeof x==="string"&&/^(0|[1-9][0-9]*)$/.test(x))return x;return null;};
  let invalidIdentity=0, zeroStamp=0;
  for(const e of events) {
    if(e.ph!=="X")continue;
    if(e.cat==="Sent"&&e.name==="ExecuteCommandLists"){
      const key=identity(e.args?.a); if(key===null){invalidIdentity++;continue;}
      const iv=interval(e); const b=e.args?.b;
      if(b===0)zeroStamp++;
      add(sends,key,{iv,tid:e.tid,kindHint:typeof b==="number"&&b>=2**63?"compute-title-kind":"not-compute-or-unknown"});
    } else if(e.tid===0&&/^submission [0-9]+$/.test(e.name??"")){
      const key=identity(e.name.slice(11)); if(key===null){invalidIdentity++;continue;}
      add(gpu,key,{iv:interval(e),tid:e.args?.["sent by"]});
    } else if(e.cat==="wait"){
      const iv=interval(e);
      add(waits,String(e.tid),{iv,reason:String(e.args?.what??"unknown")});
    }
  }
  const pairs=[], missing=[], ambiguous=[], impossible=[], orphan=[];
  for(const [id,ss] of sends){
    const gs=gpu.get(id)??[];
    if(ss.length!==1||gs.length>1){ambiguous.push(id);continue;}
    if(!gs.length){missing.push(id);continue;}
    const s=ss[0],g=gs[0];
    if(s.tid!==g.tid){ambiguous.push(id);continue;}
    // CPU call-start is not enqueue time. A timestamp before call-start is
    // a calibration/capture inconsistency, not evidence of negative queue lag.
    if(g.iv[0]<s.iv[0]||g.iv[1]<=g.iv[0]){impossible.push(id);continue;}
    pairs.push({id,cpu:s.iv,gpu:g.iv,kindHint:s.kindHint});
  }
  for(const id of gpu.keys())if(!sends.has(id))orphan.push(id);
  const allGpu=[...gpu.values()].flat().map(x=>x.iv);
  const matchedGpu=pairs.map(x=>x.gpu);
  const perThread=[...waits].map(([tid,xs])=>{
    const reasons=new Map();
    for(const x of xs)add(reasons,x.reason,x.iv);
    return {tid,wait_union_us:union(xs.map(x=>x.iv),start,end).us,
      reasons:[...reasons].map(([reason,ivs])=>({reason,union_us:union(ivs,start,end).us})).sort((a,b)=>b.union_us-a.union_us)};
  }).sort((a,b)=>b.wait_union_us-a.wait_union_us);
  const reportFrames=frames.map((d,i)=>{
    const a=markers[i], b=markers[i+1];
    return {start_us:a,end_us:b,marker_interval_us:d,
      observed_stamp_span_union_us:union(allGpu,a,b).us,
      matched_stamp_span_union_us:union(matchedGpu,a,b).us};
  });
  const lost=options.reportedLost===undefined?null:number(options.reportedLost,"reported lost events");
  return {schema:1,window_us:[start,end],frame_markers:markers.length,marker_intervals_us:{mean:span/frames.length,p50:quantile(frames,.5),p95:quantile(frames,.95),p99:quantile(frames,.99)},
    coverage:{send_records:sum([...sends.values()].map(a=>a.length)),gpu_stamp_records:sum([...gpu.values()].map(a=>a.length)),matched_unique:pairs.length,missing_gpu_ids:missing.length,ambiguous_ids:ambiguous.length,clock_or_empty_errors:impossible.length,orphan_gpu_ids:orphan.length,invalid_identities:invalidIdentity,zero_stamp_records:zeroStamp,reported_lost:lost},
    stamp_span_union_us:union(allGpu,start,end).us,
    stamp_span_sum_us:sum(allGpu.map(([a,b])=>Math.max(0,Math.min(b,end)-Math.max(a,start)))),
    matched_stamp_span_union_us:union(matchedGpu,start,end).us,
    observed_intervals:reportFrames,cpu_waits_by_thread:perThread,
    unmatched_examples:{missing:missing.slice(0,20),ambiguous:ambiguous.slice(0,20),clock_or_empty:impossible.slice(0,20),orphan:orphan.slice(0,20)},
    warnings:["These are intervals between Leila frame markers, not independently qualified rendered FPS.",
      "GPU stamps bracket submissions; they include stalls and are not shader-active time or GPU utilization.",
      "Uncovered time is unobserved, not proven GPU idle. Copy and compute queues may be missing.",
      "Title-kind flag is not native queue identity; no cross-queue dependency is inferred.",
      "Wait reasons and threads overlap; do not sum them into frame time. Chrome wake flows are heuristic.",
      "A per-fence match is structural, not proof of a producer/consumer dependency. Use explicit edges for counterfactual replay.",
      "Capture setup, timestamp lists, CPU sampling and timestamp resolution perturb execution." ]};
}

function normalizeGraph(doc) {
  requireThat(doc&&doc.schema===1&&Array.isArray(doc.nodes)&&doc.nodes.length>0,"Expected schema 1 explicit dependency graph");
  requireThat(doc.nodes.length<=250000,"Graph too large; use bounded captures");
  requireThat(Array.isArray(doc.sinks)&&doc.sinks.length>0,"Declare measured output sinks");
  const nodes=new Map();
  for(const r of doc.nodes){
    const id=string(r.id,"node id");requireThat(!nodes.has(id),`Duplicate node ${id}`);
    const start=number(r.start_us,"start_us"),end=number(r.end_us,"end_us");requireThat(end>=start,`Reversed node ${id}`);
    const lane=string(r.lane,"lane"),kind=string(r.kind,"kind");
    requireThat(Array.isArray(r.deps),`Missing explicit deps on ${id}`);
    const deps=r.deps.map(d=>({id:string(d.id,"dependency id"),reason:string(d.reason,"dependency reason"),evidence:string(d.evidence,"dependency evidence"),lag_us:number(d.lag_us??0,"edge lag")}));
    requireThat(new Set(deps.map(d=>d.id)).size===deps.length,`Duplicate dependency on ${id}`);
    nodes.set(id,{id,start,end,lane,kind,deps});
  }
  const serial=doc.serial_lanes??[];requireThat(Array.isArray(serial)&&new Set(serial).size===serial.length,"Invalid serial_lanes");
  for(const lane of serial){
    string(lane,"serial lane");
    const list=[...nodes.values()].filter(n=>n.lane===lane).sort((a,b)=>a.start-b.start||a.end-b.end||a.id.localeCompare(b.id));
    requireThat(list.length>0,`Unknown serial lane ${lane}`);
    for(let i=1;i<list.length;i++){
      const a=list[i-1],b=list[i];requireThat(a.end<=b.start,`Overlap in declared serial lane ${lane}: ${a.id}, ${b.id}`);
      if(!b.deps.some(d=>d.id===a.id))b.deps.push({id:a.id,reason:"serial-lane-order",evidence:"input explicitly declares lane serial",lag_us:0});
    }
  }
  const successors=new Map([...nodes.keys()].map(k=>[k,[]])), indegrees=new Map();
  for(const n of nodes.values()){
    indegrees.set(n.id,n.deps.length);
    let ready=0;
    for(const d of n.deps){
      const p=nodes.get(d.id);requireThat(p&&p.id!==n.id,`Missing/self predecessor ${d.id} for ${n.id}`);
      requireThat(p.end+d.lag_us<=n.start+1e-7,`Observed dependency violation ${p.id} -> ${n.id}`);
      ready=Math.max(ready,p.end+d.lag_us);
      successors.get(d.id).push(n.id);
    }
    n.residual=Math.max(0,n.start-ready);
  }
  const order=[...nodes.keys()].filter(k=>indegrees.get(k)===0);
  for(let i=0;i<order.length;i++)for(const s of successors.get(order[i])){const n=indegrees.get(s)-1;indegrees.set(s,n);if(n===0)order.push(s);}
  requireThat(order.length===nodes.size,"Dependency cycle");
  const sinks=doc.sinks.map(x=>string(x,"sink"));
  requireThat(new Set(sinks).size===sinks.length&&sinks.every(s=>nodes.has(s)),"Missing or duplicate sink");
  requireThat(sinks.every((s,i)=>!i||nodes.get(s).end>=nodes.get(sinks[i-1]).end),"Sinks are not in observed output order");
  return {nodes,order,sinks,provenance:doc.provenance??null};
}

function simulate(g, factors={}, mode="relative") {
  requireThat(["relative","frozen","idealized"].includes(mode),"Invalid replay mode");
  const kinds=new Set([...g.nodes.values()].map(n=>n.kind));
  for(const [k,v] of Object.entries(factors))requireThat(kinds.has(k)&&typeof v==="number"&&Number.isFinite(v)&&v>=0&&v<=1,`Invalid scale ${k}`);
  const done=new Map(), starts=new Map(), causes=new Map();
  for(const id of g.order){
    const n=g.nodes.get(id);let ready=0, from=null,lag=0;
    for(const d of n.deps){const t=done.get(d.id)+d.lag_us;if(t>ready){ready=t;from=d.id;lag=d.lag_us;}}
    let start=ready;
    if(mode==="relative")start+=n.residual;
    if(mode==="frozen"&&n.residual>1e-7&&n.start>ready){start=n.start;from=null;lag=0;}
    const factor=Object.prototype.hasOwnProperty.call(factors,n.kind)?factors[n.kind]:1;
    const duration=(n.end-n.start)*factor;
    starts.set(id,start);done.set(id,start+duration);causes.set(id,{from,lag,gap:Math.max(0,start-ready),duration});
  }
  const times=g.sinks.map(s=>done.get(s));
  const last=times.reduce((a,b)=>Math.max(a,b),0);
  const monotonic=times.every((t,i)=>!i||t>=times[i-1]);
  const sink=g.sinks[times.indexOf(last)];
  let cursor=sink;const path=[];
  while(cursor!==null){const n=g.nodes.get(cursor),c=causes.get(cursor);path.push({id:cursor,kind:n.kind,service_us:c.duration,unexplained_gap_us:c.gap,edge_lag_us:c.lag});cursor=c.from;}
  return {mode,last_sink_us:last,sink_finish_us:times,ordered_sinks:monotonic,
    mean_sink_interval_us:times.length>1&&monotonic?(times[times.length-1]-times[0])/(times.length-1):null,
    representative_longest_chain:path.reverse(),starts,done};
}

function graphReport(doc, selected={}) {
  const g=normalizeGraph(doc), base=simulate(g);
  for(const id of g.order){const n=g.nodes.get(id);requireThat(Math.abs(base.starts.get(id)-n.start)<1e-5&&Math.abs(base.done.get(id)-n.end)<1e-5,`Baseline cannot reproduce ${id}`);}
  const kinds=new Map();
  for(const n of g.nodes.values())kinds.set(n.kind,(kinds.get(n.kind)??0)+n.end-n.start);
  requireThat(kinds.size<=64,"Too many categories; aggregate semantically first");
  const plain=r=>{const {starts,done,...p}=r;return p;};
  const compare=f=>{
    const relative=simulate(g,f,"relative"),frozen=simulate(g,f,"frozen"),ideal=simulate(g,f,"idealized");
    return {factors:f,relative_last_us:relative.last_sink_us,relative_saving_us:base.last_sink_us-relative.last_sink_us,
      frozen_last_us:frozen.last_sink_us,frozen_saving_us:base.last_sink_us-frozen.last_sink_us,idealized_last_us:ideal.last_sink_us,
      relative_mean_sink_interval_us:relative.mean_sink_interval_us,relative_ordered_sinks:relative.ordered_sinks};
  };
  const ranked=[...kinds].map(([kind,service])=>({kind,summed_service_us:service,...compare({[kind]:0})})).sort((a,b)=>b.relative_saving_us-a.relative_saving_us||b.frozen_saving_us-a.frozen_saving_us||a.kind.localeCompare(b.kind));
  const top=ranked.slice(0,6),pairs=[];
  for(let i=0;i<top.length;i++)for(let j=i+1;j<top.length;j++){
    const a=top[i],b=top[j],pair=compare({[a.kind]:0,[b.kind]:0});pairs.push({kinds:[a.kind,b.kind],...pair,interaction_us:pair.relative_saving_us-a.relative_saving_us-b.relative_saving_us});
  }
  pairs.sort((a,b)=>b.relative_saving_us-a.relative_saving_us);
  return {schema:1,provenance:g.provenance,nodes:g.nodes.size,edges:sum([...g.nodes.values()].map(n=>n.deps.length)),
    residual_sum_us:sum([...g.nodes.values()].map(n=>n.residual)),baseline:plain(base),
    no_residual_baseline:plain(simulate(g,{},"idealized")),single_category_cuts:ranked,pair_cuts:pairs,
    selected:compare(selected),warnings:["Only the supplied edges and durations are modeled. Missing dependencies invalidate predictive use.",
      "Relative mode retains unexplained gap duration; frozen mode holds unexplained release times at their observed values. Neither is a guaranteed physical bound.",
      "Idealized mode drops unexplained gaps; it is an optimistic model result, not measured hardware performance.",
      "Zero-cost category cuts are counterfactual diagnostic ceilings for this graph, not valid workload omissions or FPS promises.",
      "Actual runtime may change queue overlap, resource contention, clock rates and workload under a proposed change. Validate natively."]};
}

function boundaryPlan(doc) {
  requireThat(doc&&doc.schema===1&&Array.isArray(doc.jobs)&&doc.jobs.length>0,"Expected schema 1 boundary jobs");
  const checks=["completeAccesses","explicitStates","noImplicitDecay","noAliasActivation","noQueries","noDeferredPublication","noResourceMutation","ownedUntilFence","noQueueWait","noCompletionObservation"];
  const max=doc.max_jobs_per_batch??16;requireThat(Number.isSafeInteger(max)&&max>=1&&max<=256,"Invalid batch bound");
  const seen=new Set();
  const jobs=doc.jobs.map(j=>{
    const id=string(j.id,"job id");requireThat(!seen.has(id),`Duplicate job ${id}`);seen.add(id);
    const queue=string(j.queue,"native queue identity");
    const boundary=String(j.boundary_before??"unknown");
    const missing=checks.filter(k=>j.certificate?.[k]!==true);
    if(typeof j.certificate?.evidence!=="string"||!j.certificate.evidence.trim())missing.push("evidence");
    const valid=Array.isArray(j.accesses);
    const accesses=valid?j.accesses.map(a=>{
      const resource=string(a.resource,"resource identity"),allocation=string(a.allocation,"allocation identity"),generation=string(a.generation,"allocation generation");
      const lo=number(a.lo,"range start"),hi=number(a.hi,"range end");
      requireThat(Number.isSafeInteger(lo)&&Number.isSafeInteger(hi)&&hi>lo,"Invalid byte range");
      requireThat(["r","w","rw"].includes(a.mode),"Invalid access mode");
      return {resource,allocation,generation,lo,hi,mode:a.mode,state:string(a.state,"explicit native state"),layout:string(a.layout,"layout identity")};
    }):[];
    if(!valid)missing.push("accesses");
    return {id,queue,boundary,missing,accesses};
  });
  const conflict=(a,b)=>{
    if(a.resource===b.resource){
      if(a.allocation!==b.allocation||a.generation!==b.generation||a.state!==b.state||a.layout!==b.layout)return "native resource identity/state/layout changed";
      if(a.mode!=="r"||b.mode!=="r")return "shared native resource with write (whole-resource conservative)";
    }
    if(a.allocation===b.allocation){
      if(a.generation!==b.generation)return "allocation generation changed";
      if(a.lo<b.hi&&b.lo<a.hi&&a.resource!==b.resource)return "overlapping physical aliases";
    }
    return null;
  };
  const batches=[], decisions=[];let batch=[];
  for(const j of jobs){
    if(!batch.length){batch=[j];continue;}
    let why=null;
    if(batch.length>=max)why="batch capacity";
    else if(j.queue!==batch[0].queue)why="different native queue";
    else if(j.boundary!=="implementation-only"&&j.boundary!=="proved-title-boundary")why="unproven or semantic boundary";
    else if(j.missing.length||batch.some(a=>a.missing.length))why="incomplete ownership/state certificate";
    else {
      outer:for(const previous of batch)for(const a of previous.accesses)for(const b of j.accesses){const c=conflict(a,b);if(c){why=c;break outer;}}
    }
    decisions.push({before:j.id,merge:why===null,reason:why??"certificate and pairwise conservative access checks passed"});
    if(why!==null){batches.push(batch.map(x=>x.id));batch=[];}
    batch.push(j);
  }
  if(batch.length)batches.push(batch.map(x=>x.id));
  return {schema:1,input_jobs:jobs.length,proposed_batches:batches,proposed_removed_boundaries:jobs.length-batches.length,decisions,
    warnings:["This is a deliberately conservative admission oracle, not a D3D12 validator or proof that input certificates are true.",
      "Do not synthesize certificates from addresses alone. Include physical mapping generation, descriptor/resource ownership and explicit native state.",
      "Unknown, real waits, aliases, shared writes, promotions/decays, query lifetimes, CPU publications and incomplete coverage retain the old boundary.",
      "Never merge across an intervening host action merely because two command buffers use disjoint bytes. The certificate must cover the full semantic boundary."]};
}

function selfTest() {
  const tests=[];const eq=(a,b)=>requireThat(JSON.stringify(a)===JSON.stringify(b),`Expected ${JSON.stringify(b)} got ${JSON.stringify(a)}`);
  const reject=(f)=>{let yes=false;try{f();}catch(_){yes=true;}requireThat(yes,"Expected rejection");};
  const test=(name,f)=>{f();tests.push(name);};
  const dep=id=>({id,reason:"fixture dependency",evidence:"synthetic fixture"});
  const n=(id,kind,lane,start_us,end_us,deps=[])=>({id,kind,lane,start_us,end_us,deps:deps.map(dep)});
  const fixture={schema:1,nodes:[n("cpu","prep","cpu",0,5),n("gpu","gpu","card",5,15,["cpu"]),n("parallel","copy","copy",0,12),n("join","present","cpu",15,16,["gpu","parallel"])],sinks:["join"]};
  test("union merges overlaps and clips",()=>eq(union([[0,8],[3,12],[15,20]],2,18).us,13));
  test("baseline exact; overlapping work not added",()=>{const x=graphReport(fixture);eq(x.baseline.last_sink_us,16);eq(x.single_category_cuts.find(c=>c.kind==="gpu").relative_saving_us,3);eq(x.single_category_cuts.find(c=>c.kind==="copy").relative_saving_us,0);});
  test("joint cuts expose masked parallel dependency",()=>{const x=graphReport(fixture);eq(x.pair_cuts.find(c=>c.kinds.includes("gpu")&&c.kinds.includes("copy")).relative_saving_us,10);});
  test("unknown gap is not credited to service",()=>{const f={schema:1,nodes:[n("a","a","a",0,2),n("b","b","b",9,10,["a"])],sinks:["b"]};const x=graphReport(f,{a:0});eq(x.selected.relative_last_us,8);eq(x.selected.frozen_last_us,10);eq(x.selected.idealized_last_us,1);});
  test("explicit serial lanes reject overlap",()=>reject(()=>normalizeGraph({...fixture,serial_lanes:["cpu"],nodes:[...fixture.nodes,n("bad","prep","cpu",2,6)]})));
  test("dependency time violation rejected",()=>reject(()=>normalizeGraph({...fixture,nodes:[...fixture.nodes,n("bad","prep","bad",1,2,["gpu"])]})));
  test("cycle rejected even with zero durations",()=>reject(()=>normalizeGraph({schema:1,nodes:[n("a","a","a",0,0,["b"]),n("b","b","b",0,0,["a"])],sinks:["b"]})));
  test("duplicate node and missing predecessor rejected",()=>{reject(()=>normalizeGraph({...fixture,nodes:[...fixture.nodes,fixture.nodes[0]]}));reject(()=>normalizeGraph({...fixture,nodes:[...fixture.nodes,n("x","x","x",0,0,["missing"])]}));});
  test("explicit lane order inserted",()=>{const f={schema:1,serial_lanes:["a"],nodes:[n("a","a","a",0,2),n("b","b","a",2,3)],sinks:["b"]};eq(graphReport(f,{a:0}).selected.relative_last_us,1);});
  const ev=(ph,name,tid,ts,dur,args={},cat)=>({ph,name,tid,ts,dur,args,cat,pid:1});
  const tr={traceEvents:[ev("i","a frame ends",9,0),ev("i","a frame ends",9,20),ev("i","a frame ends",9,40),ev("X","ExecuteCommandLists",9,1,1,{a:1,b:1},"Sent"),ev("X","submission 1",0,3,12,{"sent by":9}),ev("X","ExecuteCommandLists",9,4,1,{a:2,b:2},"Sent"),ev("X","submission 2",0,8,12,{"sent by":9}),ev("X","ExecuteCommandLists",9,25,1,{a:3,b:0},"Sent"),ev("X","wait",9,5,5,{what:"relay"},"wait"),ev("X","wait",9,7,5,{what:"relay"},"wait")]};
  test("timeline overlaps and missing stamps explicit",()=>{const r=timelineReport(tr);eq(r.coverage.matched_unique,2);eq(r.coverage.missing_gpu_ids,1);eq(r.stamp_span_sum_us,24);eq(r.stamp_span_union_us,17);eq(r.cpu_waits_by_thread[0].wait_union_us,7);});
  test("timeline duplicate fence rejected as ambiguous",()=>{const r=timelineReport({traceEvents:[...tr.traceEvents,ev("X","submission 1",0,21,2,{"sent by":9})]});eq(r.coverage.ambiguous_ids,1);eq(r.coverage.matched_unique,1);});
  test("timeline negative clock alignment is not lag",()=>{const r=timelineReport({traceEvents:[...tr.traceEvents.filter(e=>e.name!=="submission 1"),ev("X","submission 1",0,0,1,{"sent by":9})]});eq(r.coverage.clock_or_empty_errors,1);});
  test("timeline duplicate marker rejected",()=>reject(()=>timelineReport({traceEvents:[...tr.traceEvents,tr.traceEvents[0]]})));
  const cert={completeAccesses:true,explicitStates:true,noImplicitDecay:true,noAliasActivation:true,noQueries:true,noDeferredPublication:true,noResourceMutation:true,ownedUntilFence:true,noQueueWait:true,noCompletionObservation:true,evidence:"fixture"};
  const access=(resource,allocation,lo,hi,mode="w",generation="1")=>({resource,allocation,generation,lo,hi,mode,state:"UAV",layout:"linear"});
  const job=(id,accesses,more={})=>({id,queue:"direct:1",boundary_before:"implementation-only",certificate:cert,accesses,...more});
  test("disjoint certified jobs merge",()=>eq(boundaryPlan({schema:1,jobs:[job("a",[access("a","A",0,8)]),job("b",[access("b","B",0,8)])]}).proposed_batches,[["a","b"]]));
  test("shared write and overlapping aliases preserve boundary",()=>{for(const b of [access("a","A",16,24),access("b","A",4,12)])eq(boundaryPlan({schema:1,jobs:[job("a",[access("a","A",0,8)]),job("b",[b])]}).proposed_removed_boundaries,0);});
  test("generation reuse and unknown certificate preserve boundary",()=>{for(const b of [job("b",[access("b","A",16,24,"w","2")]),job("b",[],{certificate:{}}),job("b",[],{boundary_before:"title"})])eq(boundaryPlan({schema:1,jobs:[job("a",[access("a","A",0,8)]),b]}).proposed_removed_boundaries,0);});
  test("hazard against any member, not merely neighbor",()=>eq(boundaryPlan({schema:1,jobs:[job("a",[access("a","A",0,8)]),job("b",[access("b","B",0,8)]),job("c",[access("c","A",0,8)])]}).proposed_batches,[["a","b"],["c"]]));
  test("compatible shared reads can merge",()=>eq(boundaryPlan({schema:1,jobs:[job("a",[access("a","A",0,8,"r")]),job("b",[access("a","A",0,8,"r")])]}).proposed_removed_boundaries,1));
  test("batch cap and native queue respected",()=>{eq(boundaryPlan({schema:1,max_jobs_per_batch:1,jobs:[job("a",[]),job("b",[])]}).proposed_removed_boundaries,0);eq(boundaryPlan({schema:1,jobs:[job("a",[]),job("b",[],{queue:"compute:1"})]}).proposed_removed_boundaries,0);});
  return tests;
}
export { timelineReport, normalizeGraph, simulate, graphReport, boundaryPlan, selfTest };
