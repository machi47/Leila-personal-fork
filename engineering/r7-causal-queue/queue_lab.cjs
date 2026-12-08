"use strict";
// R7 independent causal queue lab; standard Node.js only.
function need(v,msg){if(!v)throw new Error(msg)}

function finite(x,label){need(typeof x==="number"&&Number.isFinite(x),label+" must be finite");return x}

function integer(x,label){need(Number.isSafeInteger(x)&&x>=0,label+" must be a nonnegative safe integer");return x}

function token(x,label){need(typeof x==="string"&&x.length>0,label+" must be a nonempty string");return x}

function union(spans,lo,hi){
  const items=spans.map(([a,b])=>[Math.max(lo,a),Math.min(hi,b)]).filter(([a,b])=>b>a).sort((a,b)=>a[0]-b[0]||a[1]-b[1]);
  let result=[];for(const [a,b] of items){const last=result[result.length-1];if(last&&a<=last[1])last[1]=Math.max(last[1],b);else result.push([a,b])}
  return {intervals:result,us:result.reduce((s,[a,b])=>s+b-a,0)}
}

function percentile(a,p){need(a.length>0,"empty distribution");const x=a.slice().sort((a,b)=>a-b);return x[Math.max(0,Math.ceil(p*x.length)-1)]}

function csv(text){
  const lines=text.replace(/^\uFEFF/,"").trimEnd().split(/\r?\n/);need(lines.length>1,"CSV needs rows");
  const names=lines.shift().split(",");need(new Set(names).size===names.length,"duplicate CSV header");
  return lines.filter(l=>l.trim()).map((l,i)=>{
    need(!l.includes('"'),"unexpected quoted CSV field at "+(i+2));const cells=l.split(",");need(cells.length===names.length,"partial row "+(i+2));
    return Object.fromEntries(names.map((n,j)=>[n,cells[j]]))
  })
}

function frameAudit(texts,startMs,endMs){
  finite(startMs,"start");finite(endMs,"end");need(endMs>startMs,"empty interval");
  const all=texts.flatMap(csv).map(r=>({r,n:integer(Number(r.host_row),"host_row"),t:finite(Number(r.elapsed_ms),"elapsed_ms")})).sort((a,b)=>a.n-b.n);
  need(all.length>1,"not enough observations");
  for(let i=1;i<all.length;i++){need(all[i].n>all[i-1].n,"duplicate host row; supply only recent segments, not first/worst samples");need(all[i].t>=all[i-1].t,"nonmonotonic elapsed clock")}
  const selected=all.filter(a=>a.t>startMs&&a.t<=endMs);need(selected.length>1,"empty selected window");
  const numeric=(r,k)=>{need(typeof r[k]==="string"&&r[k].trim()!=="","missing "+k);return finite(Number(r[k]),k)};
  const sum=k=>selected.reduce((s,a)=>s+numeric(a.r,k),0);
  for(let i=0;i<selected.length;i++){
    const {r,n,t}=selected[i];const dt=numeric(r,"frame_ms");need(dt>0,"nonpositive frame interval");
    const tp=numeric(r,"title_presents");integer(tp,"title_presents");
    if(i){need(n===selected[i-1].n+1,"missing rows in selected window");need(Math.abs(t-selected[i-1].t-dt)<=0.06,"frame interval disagrees with elapsed clock")}
    need(numeric(r,"rows_lost")===0,"rows_lost reported; not acceptance-quality");
  }
  const ms=sum("frame_ms"),titles=sum("title_presents");need(titles>0,"no title presents");
  const keys=["draws","dispatches","dropped","card_lists","card_lists_ms","card_sync_ms","card_check_ms","copyback_ms","copyback_mb","waited_card_ms","prep_ms","submit_before_prep_ms","title_in_present_ms","pipe_wait_ms","pipe_made","pipe_loaded","close_failures","empty_recoveries"];
  const per={};for(const k of keys){if(selected.every(a=>a.r[k]!==undefined&&a.r[k]!==""))per[k]=sum(k)/titles}
  const d=selected.map(a=>numeric(a.r,"frame_ms"));
  const actualStart=selected[0].t-d[0],actualEnd=selected[selected.length-1].t;
  return {requested:[startMs,endMs],actual_interval_ms:[actualStart,actualEnd],rows:selected.length,host_rows:[selected[0].n,selected[selected.length-1].n],title_presents:titles,title_present_fps:titles*1000/ms,host_interval_fps:selected.length*1000/ms,mean_ms_per_title_present:ms/titles,host_interval_p50_ms:percentile(d,.5),host_interval_p95_ms:percentile(d,.95),host_interval_p99_ms:percentile(d,.99),zero_title_rows:selected.filter(a=>numeric(a.r,"title_presents")===0).length,multi_title_rows:selected.filter(a=>numeric(a.r,"title_presents")>1).length,per_title_present_counter_sums:per,qualification:"Explicit window only. Host percentiles are not title percentiles. Title presents are not independent proof of unique rendered frames. Counters overlap, can refer to earlier flights, and are not exclusive critical path time. Require same workload, NOFG, effective settings, warmed cache and normal exit before A/B acceptance."}
}

function timelineAudit(doc,start,end){
  finite(start,"start_us");finite(end,"end_us");need(end>start,"empty interval");
  need(Array.isArray(doc.traceEvents),"not a Leila Chrome trace");
  const markers=[],sent=new Map(),runs=new Map(),waits=[];
  function exactFence(x){if(typeof x==="number"){need(Number.isSafeInteger(x)&&x>=0,"unsafe integer fence ID");return String(x)}need(typeof x==="string"&&/^\d+$/.test(x),"invalid fence ID");return BigInt(x).toString()}
  for(const e of doc.traceEvents){
    if(e.ph==="M")continue;
    const ts=finite(e.ts,"trace timestamp");
    if(e.name==="a frame ends"&&e.ph==="i")markers.push(ts);
    if(e.ph!=="X")continue;
    const dur=finite(e.dur,"trace duration");need(dur>=0,"negative trace duration");
    if(e.cat==="Sent"&&e.name==="ExecuteCommandLists"){
      const id=exactFence(e.args?.a);const a=sent.get(id)||[];a.push({start:ts,end:ts+dur,thread:e.tid});sent.set(id,a)
    }
    const m=typeof e.name==="string"&&e.tid===0&&/^submission (\d+)$/.exec(e.name);
    if(m){const id=exactFence(m[1]);const a=runs.get(id)||[];a.push({start:ts,end:ts+dur,thread:e.args?.["sent by"]});runs.set(id,a)}
    if(e.cat==="wait"&&e.name==="wait")waits.push({start:ts,end:ts+dur,thread:e.tid,what:String(e.args?.what||"unknown"),fence:exactFence(e.args?.fence||"0")})
  }
  const observed=[];let ambiguous=0,unmatched=0;
  for(const [id,rs] of runs){const ss=sent.get(id)||[];if(rs.length!==1||ss.length!==1){if(rs.length!==1||ss.length>1)ambiguous++;else unmatched++;continue}
    const r=rs[0],s=ss[0];if(r.end<=r.start||r.start+2<s.start||(r.thread!==undefined&&r.thread!==s.thread)){ambiguous++;continue}observed.push({id,...r,send:s})
  }
  const map=new Map(observed.map(r=>[r.id,r]));const selected=observed.filter(r=>r.start<end&&r.end>start);
  const coverage=union(selected.map(r=>[r.start,r.end]),start,end);
  const waitGroups=new Map(),fenceWaits=[];
  for(const w of waits.filter(w=>w.start<end&&w.end>start)){
    const a=waitGroups.get(w.thread)||[];a.push([w.start,w.end]);waitGroups.set(w.thread,a);
    if(w.fence==="0"||w.fence==="18446744073709551615")continue;
    const r=map.get(w.fence);
    if(!r){fenceWaits.push({fence:w.fence,thread:w.thread,what:w.what,match:"unavailable"});continue}
    fenceWaits.push({fence:w.fence,thread:w.thread,what:w.what,match:"exact id",overlap_wait_submission_us:Math.max(0,Math.min(end,w.end,r.end)-Math.max(start,w.start,r.start)),observed_after_submission_end_us:Math.max(0,Math.min(end,w.end)-Math.max(start,w.start,r.end))})
  }
  const validFrames=markers.sort((a,b)=>a-b).filter(x=>x>=start&&x<=end);
  return {window_us:[start,end],host_frame_markers:validFrames.length,observed_submission_envelope_union_us:coverage.us,uncovered_us:end-start-coverage.us,submission_envelopes:selected.length,unique_sent_ids:sent.size,missing_or_ambiguous_stamp_ids:unmatched+ambiguous+[...sent.keys()].filter(id=>!runs.has(id)).length,ambiguous_ids:ambiguous,wait_wall_union_by_thread:[...waitGroups].map(([thread,spans])=>({thread,us:union(spans,start,end).us})),exact_fence_wait_observations:fenceWaits,qualification:"This is the union of observed submission envelopes, NOT hardware activity. Uncovered time is not proven idle. Timestamp coverage is bounded; no lost-event field exists in the Chrome export. Exact IDs can associate recorded waits, not prove that CPU visibility was satisfied at GPU completion. Wake arrows are heuristic, not dependency certificates. Do not sum waits across threads or add envelope times to waits."}
}

function batchPlan(doc){
  need(doc.schema==="r7.queue-contract.v1"&&Array.isArray(doc.packets),"wrong queue contract schema");
  const packets=doc.packets;const ids=new Set();
  for(const p of packets){
    token(p.id,"packet id");need(!ids.has(p.id),"duplicate list recording generation/id: "+p.id);ids.add(p.id);
    token(p.queue,"queue");
    for(const k of ["complete","scopeIndependent","hardBefore","hardAfter","opaque"])need(typeof p[k]==="boolean","missing boolean "+k);
    need(Array.isArray(p.accesses),"missing accesses");
    for(const a of p.accesses){token(a.allocation,"canonical allocation");integer(a.generation,"allocation generation");integer(a.begin,"range begin");integer(a.end,"range end");need(a.end>a.begin,"empty range");token(a.native,"native resource generation-qualified id");token(a.layout,"layout/state contract");need(a.mode==="R"||a.mode==="W","unknown access mode")}
  }
  const eligible=p=>p.complete&&p.scopeIndependent&&!p.opaque;
  function conflict(a,b){
    if(a.allocation===b.allocation&&a.generation!==b.generation)return "allocation-generation-change";
    if(a.native===b.native&&a.layout!==b.layout)return "native-layout-change";
    // Refuse same-resource writes even on disjoint ranges: resource-level state/UAV
    // synchronization may otherwise be lost when the Execute scope is extended.
    if(a.native===b.native&&(a.mode==="W"||b.mode==="W"))return "same-native-resource-write";
    if(a.allocation!==b.allocation||a.begin>=b.end||b.begin>=a.end)return null;
    if(a.native!==b.native)return "physical-alias";
    if(a.mode==="W"||b.mode==="W")return "physical-hazard";
    return null
  }
  const groups=[],cuts=[];let current=[];
  const flush=()=>{if(current.length)groups.push(current.map(p=>p.id));current=[]};
  for(const p of packets){
    let reason=null;const prev=current[current.length-1];
    if(prev){
      if(prev.queue!==p.queue)reason="queue-change";
      else if(prev.hardAfter||p.hardBefore)reason="observable-boundary";
      else if(!eligible(p)||current.some(x=>!eligible(x)))reason="incomplete-or-scope-dependent";
      else outer:for(const q of current)for(const a of q.accesses)for(const b of p.accesses){const why=conflict(a,b);if(why){reason=why;break outer}}
      if(reason){cuts.push({after:prev.id,before:p.id,reason});flush()}
    }
    current.push(p)
  }
  flush();
  return {schema:doc.schema,groups,cuts,original_calls:packets.length,proposed_calls:groups.length,removed_cuts:packets.length-groups.length,qualification:"Offline certificate planner, not a production approval. complete/scopeIndependent must be proved by the producer for every native access, including indirect, descriptors, predication, copies, metadata, alias activations, residency and state decay. Preserve every actual observable cut. Different allocation identities must denote proven nonoverlapping physical backing. No timing or visual correctness inferred."}
}

function graphSchedule(doc){
  need(doc.schema==="r7.dependency-dag.v1"&&Array.isArray(doc.nodes)&&Array.isArray(doc.edges),"wrong DAG schema");need(doc.nodes.length>0,"empty graph");
  const nodes=new Map(),sink=token(doc.sink,"sink");for(const n of doc.nodes){token(n.id,"node id");need(!nodes.has(n.id),"duplicate node");need(finite(n.us,"duration")>=0,"negative duration");nodes.set(n.id,n)}
  need(nodes.has(sink),"unknown sink");
  const edgeIds=new Set();for(const e of doc.edges){token(e.id,"edge id");need(!edgeIds.has(e.id),"duplicate edge");edgeIds.add(e.id);need(nodes.has(e.from)&&nodes.has(e.to)&&e.from!==e.to,"invalid edge");need(e.kind==="required"||e.kind==="candidate","invalid edge type");token(e.reason,"reason");token(e.evidence,"evidence")}
  function run(omit){
    const ins=new Map([...nodes.keys()].map(k=>[k,[]])),outs=new Map([...nodes.keys()].map(k=>[k,[]])),degree=new Map([...nodes.keys()].map(k=>[k,0]));
    for(const e of doc.edges){if(e.id===omit)continue;ins.get(e.to).push(e.from);outs.get(e.from).push(e.to);degree.set(e.to,degree.get(e.to)+1)}
    const ready=[...nodes.keys()].filter(k=>degree.get(k)===0).sort();const order=[],end=new Map(),prev=new Map();
    while(ready.length){const id=ready.shift();let at=0,p=null;for(const x of ins.get(id)){if(end.get(x)>at){at=end.get(x);p=x}}end.set(id,at+nodes.get(id).us);prev.set(id,p);order.push(id);for(const to of outs.get(id)){degree.set(to,degree.get(to)-1);if(degree.get(to)===0)ready.push(to)}ready.sort()}
    need(order.length===nodes.size,"cycle in dependency graph");
    const path=[];for(let id=sink;id!==null;id=prev.get(id))path.push(id);path.reverse();
    return {makespan_us:end.get(sink),path}
  }
  const baseline=run(null);const sensitivity=doc.edges.filter(e=>e.kind==="candidate").map(e=>{const alternative=run(e.id);return {edge:e.id,reason:e.reason,optimistic_saving_us:baseline.makespan_us-alternative.makespan_us,alternative_path:alternative.path}}).sort((a,b)=>b.optimistic_saving_us-a.optimistic_saving_us||a.edge.localeCompare(b.edge));
  return {baseline,sensitivity,qualification:"Explicit max-plus dependency model only; include all real resource/queue constraints as edges. Candidate edges are counterfactual hypotheses, NOT legal removals. Savings are not additive and no FPS is inferred. Use native tests to prove equivalence."}
}

function selfTest(){
 let tests=0;function eq(a,b,msg){need(JSON.stringify(a)===JSON.stringify(b),msg+": "+JSON.stringify(a));tests++}function bad(fn,msg){let failed=false;try{fn()}catch(e){failed=true}need(failed,msg);tests++}
 eq(union([[0,5],[2,9],[10,20]],1,12).us,10,"union excludes overlap");
 const p=(id,a,opts={})=>({id,queue:"direct",complete:true,scopeIndependent:true,hardBefore:false,hardAfter:false,opaque:false,accesses:a,...opts});
 const access=(allocation,begin,end,mode="R",native=allocation,generation=1,layout="read")=>({allocation,begin,end,mode,native,generation,layout});
 const plan=packets=>batchPlan({schema:"r7.queue-contract.v1",packets});
 eq(plan([p("A",[access("a",0,8,"W")]),p("B",[access("b",0,8,"W")])]).groups,[["A","B"]],"independent writes");
 eq(plan([p("A",[access("a",0,8)]),p("B",[access("a",4,12)])]).removed_cuts,1,"read/read same layout");
 eq(plan([p("A",[access("a",0,8,"W")]),p("B",[access("a",8,16,"R")])]).cuts[0].reason,"same-native-resource-write","resource-wide hazard");
 eq(plan([p("A",[access("a",0,8,"R","a0")]),p("B",[access("a",4,12,"R","a1")])]).cuts[0].reason,"physical-alias","read alias");
 eq(plan([p("A",[access("a",0,8,"R","a0")]),p("B",[access("a",100,108,"R","a1",2)])]).cuts[0].reason,"allocation-generation-change","reused allocation");
 eq(plan([p("A",[access("a",0,8)]),p("B",[access("a",0,8,"R","a",1,"copy-source")])]).cuts[0].reason,"native-layout-change","layout");
 eq(plan([p("A",[],{scopeIndependent:false}),p("B",[])]).removed_cuts,0,"decay dependency");
 eq(plan([p("A",[]),p("B",[],{hardBefore:true})]).removed_cuts,0,"signal boundary");
 eq(plan([p("A",[]),p("B",[],{opaque:true}),p("C",[])]).groups,[["A"],["B"],["C"]],"unknown remains singleton");
 eq(plan([p("A",[access("a",0,8,"W","a0")]),p("B",[access("b",0,8)]),p("C",[access("a",0,8,"R","a1")])]).groups,[["A","B"],["C"]],"test all members not just neighbor");
 bad(()=>plan([p("A",[]),p("A",[])]),"duplicate generation refused");
 bad(()=>plan([p("A",[{...access("a",0,8),end:0}])]),"zero range refused");
 const g={schema:"r7.dependency-dag.v1",sink:"B",nodes:[{id:"A",us:10},{id:"C",us:6},{id:"B",us:5}],edges:[{id:"x",from:"A",to:"B",kind:"candidate",reason:"global cut",evidence:"fixture"},{id:"y",from:"C",to:"B",kind:"required",reason:"data",evidence:"fixture"}]};
 eq(graphSchedule(g).baseline.makespan_us,15,"max-plus baseline");eq(graphSchedule(g).sensitivity[0].optimistic_saving_us,4,"alternative dependency limits saving");
 bad(()=>graphSchedule({...g,edges:[...g.edges,{id:"z",from:"B",to:"A",kind:"required",reason:"cycle",evidence:"fixture"}]}),"cycle refused");
 const head="host_row,elapsed_ms,frame_ms,title_presents,rows_lost,draws,dispatches\n";
 const f=frameAudit([head+"2,20,10,0,0,8,2\n3,30,10,2,0,8,2\n",head+"1,10,10,1,0,8,2\n"],0,30);
 eq(f.title_present_fps,100,"title cadence includes zero/multiple rows");eq(f.host_interval_p95_ms,10,"host p95");eq(f.per_title_present_counter_sums.draws,8,"counter denominator");
 bad(()=>frameAudit([head+"1,10,10,1,0,8,2\n3,30,10,1,0,8,2"],0,30),"ring gap refused");
 bad(()=>frameAudit([head+"1,10,10,1,0,8,2\n2,20,10,1,1,8,2"],0,30),"lost refused");
 const e=(name,ts,dur,tid,cat,args)=>({name,ts,dur,tid,cat,args,ph:"X"});
 const trace={traceEvents:[e("ExecuteCommandLists",1,1,7,"Sent",{a:10}),e("submission 10",3,4,0,undefined,{"sent by":7}),e("ExecuteCommandLists",2,1,8,"Sent",{a:11}),e("submission 11",5,4,0,undefined,{"sent by":8}),e("wait",3,7,9,"wait",{what:"fence",fence:"10"}),e("wait",4,3,9,"wait",{what:"nested",fence:"12"})]};
 const t=timelineAudit(trace,0,10);eq(t.observed_submission_envelope_union_us,6,"overlapping GPU spans union");eq(t.wait_wall_union_by_thread[0].us,7,"nested wait not counted twice");eq(t.exact_fence_wait_observations[0].observed_after_submission_end_us,3,"exact id residual");eq(t.exact_fence_wait_observations[1].match,"unavailable","no next-fence substitution");
 return {passed:tests,failed:0}
}

if(require.main===module){try{const fs=require("node:fs");const [mode,...args]=process.argv.slice(2);const load=p=>JSON.parse(fs.readFileSync(p,"utf8"));let result;if(mode==="--self-test")result=selfTest();else if(mode==="frames"){need(args.length>=3,"frames START_MS END_MS CSV...");result=frameAudit(args.slice(2).map(p=>fs.readFileSync(p,"utf8")),Number(args[0]),Number(args[1]));}else if(mode==="timeline"){need(args.length===3,"timeline TRACE_JSON START_US END_US");result=timelineAudit(load(args[0]),Number(args[1]),Number(args[2]));}else if(mode==="batch"){need(args.length===1,"batch CONTRACT_JSON");result=batchPlan(load(args[0]));}else if(mode==="dag"){need(args.length===1,"dag GRAPH_JSON");result=graphSchedule(load(args[0]));}else throw Error("usage: --self-test | frames START_MS END_MS CSV... | timeline TRACE_JSON START_US END_US | batch CONTRACT_JSON | dag GRAPH_JSON");console.log(JSON.stringify(result,null,2));}catch(error){console.error(error.message);process.exitCode=1;}}
module.exports={frameAudit,timelineAudit,batchPlan,graphSchedule,selfTest};
