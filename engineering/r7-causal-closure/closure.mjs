#!/usr/bin/env node
// R7 causal closure: independent reference tools. Node.js >= 18; no dependencies.
// Never modifies game files or runs gameplay. All outputs are local JSON.
import fs from "node:fs";
import process from "node:process";
function check(ok,msg){if(!ok)throw new Error(msg)}

function finite(n,name){check(typeof n==="number"&&Number.isFinite(n)&&n>=0,`invalid ${name}`);return n}

function union(intervals,lo=-Infinity,hi=Infinity){
 const xs=intervals.map(([a,b])=>[Math.max(a,lo),Math.min(b,hi)]).filter(([a,b])=>b>a).sort((a,b)=>a[0]-b[0]||a[1]-b[1]);
 let total=0,end=-Infinity;
 for(const [a,b] of xs){total+=Math.max(0,b-Math.max(a,end));end=Math.max(end,b)}
 return total;
}

function validateGraph(g){
 check(g&&g.schema===1&&Array.isArray(g.nodes)&&Array.isArray(g.edges)&&Array.isArray(g.interventions),"invalid graph schema");
 check(["synthetic","observed"].includes(g.evidence),"evidence must be synthetic or observed");
 check(g.nodes.length>0&&g.nodes.length<=20000&&g.edges.length<=200000&&g.interventions.length<=8,"graph size exceeds bounds");
 const nodes=new Map(),edges=new Map(),interventions=new Set();
 for(const n of g.nodes){check(typeof n.id==="string"&&n.id.length>0&&!nodes.has(n.id),"duplicate or missing node ID");finite(n.us,`${n.id}.us`);finite(n.releaseUs??0,`${n.id}.releaseUs`);check(["required","candidate","unknown"].includes(n.cost),"node cost classification missing");nodes.set(n.id,n);if(g.evidence==="observed"){finite(n.startUs,`${n.id}.startUs`);finite(n.endUs,`${n.id}.endUs`);check(Math.abs(n.endUs-n.startUs-n.us)<=0.01,`duration mismatch ${n.id}`)}}
 check(nodes.has(g.sink),"unknown sink");
 for(const e of g.edges){check(typeof e.id==="string"&&e.id.length>0&&!edges.has(e.id)&&nodes.has(e.from)&&nodes.has(e.to)&&e.from!==e.to,"invalid or duplicate edge");check(["required","candidate","unknown"].includes(e.kind),"invalid edge classification");finite(e.lagUs??0,`${e.id}.lagUs`);edges.set(e.id,e)}
 for(const i of g.interventions){check(typeof i.id==="string"&&i.id&&!interventions.has(i.id),"duplicate intervention");interventions.add(i.id);check(Array.isArray(i.cut??[])&&Array.isArray(i.reduce??[]),"bad intervention");for(const id of i.cut??[])check(edges.get(id)?.kind==="candidate",`cannot cut unproven/required edge ${id}`);for(const x of i.reduce??[]){check(nodes.get(x.node)?.cost==="candidate",`cannot reduce unclassified/required cost ${x.node}`);check(Number.isFinite(x.fraction)&&x.fraction>=0&&x.fraction<=1,"bad duration fraction")}}
 check((g.nodes.length+g.edges.length)*(1<<g.interventions.length)<=20000000,"counterfactual budget exceeded; partition capture into windows");
 return {nodes,edges};
}

function schedule(g,index,chosen=[]){
 const cuts=new Set(),factors=new Map(),picked=new Set(chosen);
 for(const x of g.interventions)if(picked.has(x.id)){for(const e of x.cut??[])cuts.add(e);for(const r of x.reduce??[])factors.set(r.node,Math.min(factors.get(r.node)??1,r.fraction))}
 const succ=new Map(),indeg=new Map(),start=new Map(),finish=new Map(),pred=new Map(),order=[];
 for(const n of g.nodes){succ.set(n.id,[]);indeg.set(n.id,0);start.set(n.id,n.releaseUs??0)}
 for(const e of g.edges){if(cuts.has(e.id))continue;succ.get(e.from).push(e);indeg.set(e.to,indeg.get(e.to)+1)}
 const ready=g.nodes.filter(n=>indeg.get(n.id)===0).map(n=>n.id);
 for(let pos=0;pos<ready.length;pos++){const id=ready[pos],n=index.nodes.get(id),end=start.get(id)+n.us*(factors.get(id)??1);check(Number.isFinite(end),"schedule overflow");finish.set(id,end);order.push(id);for(const e of succ.get(id)){const arrival=end+(e.lagUs??0);if(arrival>start.get(e.to)){start.set(e.to,arrival);pred.set(e.to,e)}const count=indeg.get(e.to)-1;indeg.set(e.to,count);if(!count)ready.push(e.to)}}
 check(order.length===g.nodes.length,"cyclic dependency graph; do not hide cycles by cutting edges");
 const path=[];let id=g.sink;while(id!==undefined){const e=pred.get(id);path.push({node:id,startUs:start.get(id),endUs:finish.get(id),incoming:e?.id??null});id=e?.from}
 const latest=new Map([[g.sink,finish.get(g.sink)]]);
 for(let i=order.length-1;i>=0;i--){const u=order[i];for(const e of succ.get(u)){if(!latest.has(e.to))continue;const v=index.nodes.get(e.to);const limit=latest.get(e.to)-v.us*(factors.get(e.to)??1)-(e.lagUs??0);latest.set(u,Math.min(latest.get(u)??Infinity,limit))}}
 const slack=Object.fromEntries([...latest].map(([k,v])=>[k,v-finish.get(k)]));
 return {sinkUs:finish.get(g.sink),path:path.reverse(),start,finish,slack};
}

function solve(g){
 const idx=validateGraph(g),baseline=schedule(g,idx),tolerance=finite(g.toleranceUs??100,"toleranceUs");
 let maxResidual=0,violations=[];
 if(g.evidence==="observed"){
  check(typeof g.provenance==="string"&&g.provenance.trim().length>0,"observed graph needs provenance");
  for(const n of g.nodes){const err=Math.max(Math.abs(n.startUs-baseline.start.get(n.id)),Math.abs(n.endUs-baseline.finish.get(n.id)));maxResidual=Math.max(maxResidual,err);if(err>tolerance)violations.push({node:n.id,residualUs:err})}
 }
 const common={schema:1,evidence:g.evidence,baselineSinkUs:baseline.sinkUs,criticalPath:baseline.path,slackUs:baseline.slack,maxResidualUs:maxResidual,baselineAccepted:violations.length===0,violations:violations.slice(0,30),warning:"Counterfactual graph results are conditional model estimates, never hardware FPS, correctness proofs, or measured gains. Unknown constraints must be retained. Multi-frame latency is not throughput."};
 if(violations.length)return {...common,ranked:[],refused:"Baseline mismatch: add the missing observed constraints or correct clock/attribution before ranking."};
 const ranked=[];
 for(let mask=1;mask<(1<<g.interventions.length);mask++){const chosen=g.interventions.filter((_,i)=>mask&(1<<i)).map(i=>i.id);const s=schedule(g,idx,chosen);ranked.push({chosen,sinkUs:s.sinkUs,savedUs:baseline.sinkUs-s.sinkUs,criticalPath:s.path.map(p=>p.node)})}
 ranked.sort((a,b)=>b.savedUs-a.savedUs||a.chosen.length-b.chosen.length||a.chosen.join(",").localeCompare(b.chosen.join(",")));
 return {...common,ranked};
}

function traceReport(doc,first,last){
 check(doc&&Array.isArray(doc.traceEvents),"expected Leila Chrome trace JSON");
 check(doc.traceEvents.length<=2000000,"trace too large; take bounded capture");
 const spans=[],frames=[],fences=new Set(),waits=[],flows=new Map();let invalid=0;
 for(const e of doc.traceEvents){
  if(e.name==="a frame ends"&&e.ph==="i"&&Number.isFinite(e.ts)){frames.push(e.ts);continue}
  if(e.cat==="wake"&&(e.ph==="s"||e.ph==="f")&&Number.isFinite(e.ts)&&e.id!==undefined){const k=String(e.pid??1)+":"+String(e.id);const a=flows.get(k)??[];a.push({phase:e.ph,ts:e.ts,tid:e.tid});flows.set(k,a);continue}
  if(e.ph!=="X")continue;
  if(!Number.isFinite(e.ts)||!Number.isFinite(e.dur)||e.dur<0){invalid++;continue}
  const p={a:e.ts,b:e.ts+e.dur,tid:String(e.tid),name:e.name??"",cat:e.cat??"",args:e.args??{}};
  if(!Number.isFinite(p.b)){invalid++;continue}
  spans.push(p);
  if(p.tid==="0"&&/^submission \d+$/.test(p.name))fences.add(p.name.slice(11));
  if(p.cat==="wait")waits.push(p);
 }
 const marks=[...new Set(frames)].sort((a,b)=>a-b);
 check(Number.isInteger(first)&&Number.isInteger(last)&&first>=0&&last>first&&last<marks.length,`choose frame boundaries 0..${marks.length-1} explicitly`);
 const lo=marks[first],hi=marks[last],count=last-first;check(hi>lo,"empty capture window");
 const scoped=spans.filter(s=>s.b>lo&&s.a<hi);
 const gpu=scoped.filter(s=>s.tid==="0"&&/^submission \d+$/.test(s.name));
 const work=union(gpu.map(s=>[s.a,s.b]),lo,hi);
 const wBy=new Map(),byCause=new Map();
 for(const w of waits){if(w.b<=lo||w.a>=hi)continue;const t=wBy.get(w.tid)??[];t.push([w.a,w.b]);wBy.set(w.tid,t);const label=String(w.args.what??w.name);const c=byCause.get(label)??{intervals:[],count:0,matched:0,unknown:0};c.intervals.push([w.a,w.b]);c.count++;const f=String(w.args.fence??"0");if(fences.has(f)&&f!=="0")c.matched++;else c.unknown++;byCause.set(label,c)}
 const sortedCause=[...byCause].map(([label,v])=>({label,count:v.count,unionUs:union(v.intervals,lo,hi),matchingSubmissionIds:v.matched,unmatchedOrNonFence:v.unknown})).sort((a,b)=>b.unionUs-a.unionUs);
 let validFlows=0,invalidFlows=0;for(const a of flows.values()){if(a.length===2){const s=a.find(x=>x.phase==="s"),f=a.find(x=>x.phase==="f");if(s&&f&&s.ts<=f.ts&&s.tid!==f.tid){if(f.ts>=lo&&f.ts<=hi)validFlows++;continue}}invalidFlows++}
 return {schema:1,frameMarkers:marks.length,selected:{first,last,count,loUs:lo,hiUs:hi,markerIntervalMeanUs:(hi-lo)/count},recordedGpuScopeUnionUs:work,uncoveredWindowUs:hi-lo-work,gpuScopeCount:gpu.length,waitsByThread:[...wBy].map(([tid,x])=>({tid,unionUs:union(x,lo,hi)})).sort((a,b)=>b.unionUs-a.unionUs),waitReasons:sortedCause,validWakeFlowHints:validFlows,invalidWakeFlowHints:invalidFlows,invalidSpans:invalid,warning:"Frame markers can include non-title presents. GPU timestamp spans are command submission scopes, not hardware shader busy. Per-thread or per-reason waits overlap. Wake flow and fence IDs are correlation hints, not proof of a dependency. Inspect capture loss/clock calibration separately. No automatic causal graph is invented."};
}

function projectBarrier(c){
 const fallback=(reason)=>({action:"legacy-conservative",reason});
 if(c?.schema!==1||c.kind!=="buffer"||!["direct","compute"].includes(c.queue))return fallback("unsupported barrier class");
 // Evidence assertions must be supplied by a trusted recording/ownership adapter, not inferred from title flags.
 const mandatory=["coverageComplete","generationValidated","canonicalResource","exclusivePhysicalOwner","noAliasActivation","noRemap","noHiddenRuntimeAccess","noSplitOrDiscard","queueLegal","existingStateCompatible","noCrossQueueDependency","sameExecuteScope"];
 for(const k of mandatory)if(c.proof?.[k]!==true)return fallback(`missing ${k}`);
 if(typeof c.resource!=="string"||!c.resource||!Number.isSafeInteger(c.generation)||c.generation<=0)return fallback("invalid resource generation");
 if(!Array.isArray(c.before)||!Array.isArray(c.after)||!c.before.length||!c.after.length)return fallback("empty access coverage");
 const side=(xs)=>{const types=new Set();for(const a of xs){if(a.resource!==c.resource||a.generation!==c.generation||a.sync!=="COMPUTE_SHADING"||!["UNORDERED_ACCESS","SHADER_RESOURCE"].includes(a.access)||!["read","write"].includes(a.mode)||a.mode==="write"&&a.access!=="UNORDERED_ACCESS")return null;types.add(a.access)}return types.size===1?[...types][0]:null};
 const before=side(c.before),after=side(c.after);
 if(!before||!after)return fallback("mixed or unsupported host accesses");
 if(![...c.before,...c.after].some(a=>a.mode==="write"))return fallback("read/read elision is outside this slice");
 return {action:"enhanced-buffer",resource:c.resource,generation:c.generation,syncBefore:"COMPUTE_SHADING",syncAfter:"COMPUTE_SHADING",accessBefore:before,accessAfter:after,offset:0,size:"UINT64_MAX",warning:"Reference projection only; adapter must prove the supplied host-use assertions and validate native D3D12 state/order."};
}

function batchPlan(input){
 check(input?.schema===1&&Array.isArray(input.lists)&&input.lists.length<=50000,"invalid batch schema");
 const maxLists=input.maxLists??16;check(Number.isInteger(maxLists)&&maxLists>=2&&maxLists<=64,"maxLists out of bounds");
 const ids=new Set(),groups=[];let current=null;
 const keys=["closed","allocatorRetained","resourcesRetained","completePhysicalAccesses","noHiddenAccess","noImplicitDecayDependence","noAliasingOrMappingBoundary","noQueryOrPresentationBoundary","intermediateCompletionUnobservable","noExternalFenceOrWait"];
 const eligible=(x)=>{
  if(typeof x.queue!=="string"||!x.queue.trim()||!keys.every(k=>x.proof?.[k]===true)||!Array.isArray(x.accesses)||!x.accesses.length)return false;
  const generations=new Map();
  for(const a of x.accesses){
   if(!a||typeof a.physical!=="string"||!a.physical.length||!Number.isSafeInteger(a.generation)||a.generation<=0||!["read","write"].includes(a.mode))return false;
   if(generations.has(a.physical)&&generations.get(a.physical)!==a.generation)return false;
   generations.set(a.physical,a.generation);
  }
  return true;
 };
 for(const x of input.lists){
  check(typeof x.id==="string"&&x.id&&!ids.has(x.id),"duplicate list identity");ids.add(x.id);
  if(!eligible(x)){current=null;groups.push({queue:x.queue??"unknown",ids:[x.id],reason:"unproven boundary/access/lifetime"});continue}
  // Entire physical allocation is the conservative conflict granule; generation mismatch on a reused identity is a conflict.
  const hazard=current&&x.accesses.some(a=>{const p=current.access.get(a.physical);return p&&(p.generation!==a.generation||p.write||a.mode==="write")});
  if(!current||current.group.queue!==x.queue||current.group.ids.length>=maxLists||hazard){const group={queue:x.queue,ids:[],reason:hazard?"physical dependency": "eligible contiguous group"};groups.push(group);current={group,access:new Map()}}
  current.group.ids.push(x.id);
  for(const a of x.accesses){const p=current.access.get(a.physical);current.access.set(a.physical,{generation:a.generation,write:a.mode==="write"||p?.write===true})}
 }
 return {schema:1,lists:input.lists.length,groups,proposedExecuteCalls:groups.length,originalCalls:input.lists.length,warning:"Reference grouping of already prepared single-list submissions. No reordering. Must not remove real title waits/fences, state transitions, implicit scope dependencies, or intermediate retirement observers. Requires native adapter proof and validation."};
}

function selftest(){
 let n=0;const eq=(a,b,msg)=>{check(JSON.stringify(a)===JSON.stringify(b),msg+`: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);n++};const throws=(fn,msg)=>{let hit=false;try{fn()}catch(e){hit=true}check(hit,msg);n++};
 eq(union([[0,10],[2,3],[8,15],[20,22]],1,21),15,"interval union");
 const g={schema:1,evidence:"synthetic",nodes:[{id:"cpu",us:5,cost:"required"},{id:"gpu",us:18,cost:"candidate"},{id:"copy",us:12,cost:"candidate"},{id:"tail",us:3,cost:"required"}],edges:[{id:"a",from:"cpu",to:"gpu",kind:"required"},{id:"b",from:"cpu",to:"copy",kind:"required"},{id:"serial",from:"gpu",to:"copy",kind:"candidate"},{id:"c",from:"gpu",to:"tail",kind:"required"},{id:"d",from:"copy",to:"tail",kind:"required"}],sink:"tail",interventions:[{id:"parallel",cut:["serial"]},{id:"gpu-fast",reduce:[{node:"gpu",fraction:.5}]}]};
 const s=solve(g);eq(s.baselineSinkUs,38,"baseline");eq(s.ranked[0].savedUs,18,"interaction: competing branch limits combined cut");eq(s.ranked.find(x=>x.chosen.length===1&&x.chosen[0]==="parallel").savedUs,12,"dependency cut");eq(s.ranked.find(x=>x.chosen.length===1&&x.chosen[0]==="gpu-fast").savedUs,9,"duration cut");eq(s.slackUs.tail,0,"sink slack");
 throws(()=>solve({...g,interventions:[{id:"unsafe",cut:["a"]}]}),"required edge removal rejected");throws(()=>solve({...g,edges:[...g.edges,{id:"cycle",from:"tail",to:"cpu",kind:"unknown"}]}),"cycle rejected");throws(()=>solve({...g,interventions:[{id:"bad",reduce:[{node:"cpu",fraction:0}]}]}),"required cost reduction rejected");
 const measured={...g,evidence:"observed",provenance:"synthetic selftest",toleranceUs:.01,nodes:g.nodes.map((x,i)=>({...x,startUs:[0,5,23,35][i],endUs:[5,23,35,38][i]}))};eq(solve(measured).baselineAccepted,true,"observed baseline exact");measured.nodes[1].startUs+=1;measured.nodes[1].endUs+=1;eq(solve(measured).ranked.length,0,"unexplained timing refuses ranking");
 const tr=traceReport({traceEvents:[{ph:"i",name:"a frame ends",ts:0},{ph:"i",name:"a frame ends",ts:100},{ph:"X",tid:0,name:"submission 1",ts:10,dur:60},{ph:"X",tid:0,name:"submission 2",ts:20,dur:10},{ph:"X",tid:0,name:"submission 3",ts:60,dur:30},{ph:"X",tid:9,cat:"wait",ts:0,dur:40,args:{fence:"1",what:"gpu"}},{ph:"X",tid:9,cat:"wait",ts:20,dur:40,args:{fence:"99",what:"gpu"}}]},0,1);eq(tr.recordedGpuScopeUnionUs,80,"nested scope union");eq(tr.waitsByThread[0].unionUs,60,"overlapping thread wait union");eq(tr.waitReasons[0].matchingSubmissionIds,1,"fence hint count");throws(()=>traceReport({traceEvents:[]},0,1),"missing frame boundaries refused");
 const bp={schema:1,kind:"buffer",queue:"direct",resource:"R",generation:2,proof:Object.fromEntries(["coverageComplete","generationValidated","canonicalResource","exclusivePhysicalOwner","noAliasActivation","noRemap","noHiddenRuntimeAccess","noSplitOrDiscard","queueLegal","existingStateCompatible","noCrossQueueDependency","sameExecuteScope"].map(k=>[k,true])),before:[{resource:"R",generation:2,sync:"COMPUTE_SHADING",access:"UNORDERED_ACCESS",mode:"write"}],after:[{resource:"R",generation:2,sync:"COMPUTE_SHADING",access:"SHADER_RESOURCE",mode:"read"}]};
 eq(projectBarrier(bp).accessAfter,"SHADER_RESOURCE","precise access projection");for(const k of Object.keys(bp.proof))eq(projectBarrier({...bp,proof:{...bp.proof,[k]:false}}).action,"legacy-conservative",`refuse ${k}`);eq(projectBarrier({...bp,after:[{...bp.after[0],generation:3}]}).action,"legacy-conservative","generation mismatch");eq(projectBarrier({...bp,after:[{...bp.after[0],sync:"PIXEL_SHADING"}]}).action,"legacy-conservative","unsupported scope");eq(projectBarrier({...bp,after:[{...bp.after[0],mode:"write"}]}).action,"legacy-conservative","SRV write refusal");
 const proof=Object.fromEntries(["closed","allocatorRetained","resourcesRetained","completePhysicalAccesses","noHiddenAccess","noImplicitDecayDependence","noAliasingOrMappingBoundary","noQueryOrPresentationBoundary","intermediateCompletionUnobservable","noExternalFenceOrWait"].map(k=>[k,true]));
 const item=(id,physical,mode="read",generation=1,over={})=>({id,queue:"direct",proof:{...proof},accesses:[{physical,generation,mode}],...over});
 const b=batchPlan({schema:1,lists:[item("A","P","write"),item("B","Q","read"),item("C","P","read"),item("D","P","read"),item("E","P","read",2),item("F","R","read",1,{proof:{...proof,intermediateCompletionUnobservable:false}}),item("G","S"),item("H","T","read",1,{queue:"compute"})]});
 eq(b.groups.map(x=>x.ids),[["A","B"],["C","D"],["E"],["F"],["G"],["H"]],"batch conflict, generation, observable boundary, queue");for(const k of Object.keys(proof)){const a=batchPlan({schema:1,lists:[item("A","P"),item("B","Q","read",1,{proof:{...proof,[k]:false}})]});eq(a.proposedExecuteCalls,2,`batch refuse ${k}`)}throws(()=>batchPlan({schema:1,lists:[item("A","P"),item("A","Q")]}),"duplicate list");
 eq(batchPlan({schema:1,lists:[item("A","P"),item("B","Q","read",1,{accesses:[{physical:"Q",generation:1,mode:"read"},{physical:"Q",generation:2,mode:"read"}]})]}).proposedExecuteCalls,2,"intra-list generation conflict");
 return {tests:n,status:"pass",scope:"pure executable model and trace parser; not native D3D12 or gameplay"};
}

function main(){
 const [mode,path,...args]=process.argv.slice(2);
 if(mode==="selftest"){console.log(JSON.stringify(selftest(),null,2));return}
 if(!["solve","trace","barrier","batch"].includes(mode)||!path)throw new Error("usage: node closure.mjs selftest | solve GRAPH.json | trace TIMELINE.json FIRST LAST | barrier PROOF.json | batch LISTS.json");
 const stat=fs.statSync(path);if(!stat.isFile()||stat.size>128*1024*1024)throw new Error("input must be a regular file <=128 MiB; use bounded captures");
 const data=JSON.parse(fs.readFileSync(path,"utf8").replace(/^\uFEFF/,""));
 let output;
 if(mode==="solve")output=solve(data);
 if(mode==="trace")output=traceReport(data,Number(args[0]),Number(args[1]));
 if(mode==="barrier")output=projectBarrier(data);
 if(mode==="batch")output=batchPlan(data);
 console.log(JSON.stringify(output,null,2));
}
try{main()}catch(e){console.error("r7 closure:",e.message);process.exitCode=1}
