"use strict";
// R6 causal timing closure: no external dependencies; Node >=18.
function check(ok,message){if(!ok)throw Error(message)}

function num(x,name){check(typeof x==="number"&&Number.isFinite(x)&&x>=0,`invalid ${name}`);return x}

function string(x,name){check(typeof x==="string"&&x.trim().length>0,`missing ${name}`);return x}

function union(spans){
 const sorted=spans.filter(([a,b])=>b>a).map(x=>x.slice()).sort((a,b)=>a[0]-b[0]||a[1]-b[1]);
 const merged=[];
 for(const [a,b] of sorted){const p=merged[merged.length-1];if(p&&a<=p[1])p[1]=Math.max(p[1],b);else merged.push([a,b])}
 return {intervals:merged,us:merged.reduce((n,[a,b])=>n+b-a,0)}
}

function pct(values,p){const a=values.slice().sort((x,y)=>x-y);return a.length?a[Math.max(0,Math.ceil(a.length*p)-1)]:null}

function schedule(nodes,edges,start,end){
 check(Array.isArray(nodes)&&nodes.length>1&&nodes.length<=200000,"invalid node count");
 const map=new Map(),incoming=new Map(),out=new Map();
 for(const n of nodes){string(n.id,"node id");check(!map.has(n.id),"duplicate node "+n.id);num(n.duration_us,n.id);map.set(n.id,n);incoming.set(n.id,[]);out.set(n.id,[])}
 check(map.has(start)&&map.has(end)&&start!==end,"invalid endpoints");
 check(map.get(start).duration_us===0&&map.get(end).duration_us===0,"endpoints must be zero-duration");
 const ids=new Set(),pairs=new Set();
 for(const e of edges){string(e.id,"edge id");string(e.basis,"edge evidence");check(["required","hypothesis","unknown"].includes(e.kind),"invalid edge kind");check(map.has(e.from)&&map.has(e.to)&&e.from!==e.to,"invalid edge endpoints");check(!ids.has(e.id),"duplicate edge id");ids.add(e.id);const k=JSON.stringify([e.from,e.to]);check(!pairs.has(k),"duplicate dependency");pairs.add(k);incoming.get(e.to).push(e);out.get(e.from).push(e)}
 check(!incoming.get(start).length&&!out.get(end).length,"endpoints have invalid dependencies");
 const degree=new Map([...incoming].map(([k,v])=>[k,v.length]));
 const ready=[...map.keys()].filter(k=>degree.get(k)===0).sort();
 const finish=new Map(),begin=new Map(),parent=new Map(),top=[];
 for(let i=0;i<ready.length;i++){const id=ready[i],n=map.get(id),deps=incoming.get(id);let b=0,p=null;
   for(const e of deps){let f=finish.get(e.from);check(f!==undefined,"topological error");if(f>b||(f===b&&(p===null||e.from<p))){b=f;p=e.from}}
   if(id!==start&&deps.length===0)throw Error("unrooted node "+id);
   begin.set(id,b);finish.set(id,b+n.duration_us);parent.set(id,p);top.push(id);
   for(const e of out.get(id)){const d=degree.get(e.to)-1;degree.set(e.to,d);if(!d)ready.push(e.to)}
 }
 check(top.length===nodes.length,"dependency cycle");
 const latest=new Map([[end,finish.get(end)]]);
 for(const id of top.slice().reverse()){if(id===end)continue;const next=out.get(id).filter(e=>latest.has(e.to));if(next.length)latest.set(id,next.reduce((v,e)=>Math.min(v,latest.get(e.to)),Infinity)-map.get(id).duration_us)}
 const path=[];for(let id=end;id!==null;id=parent.get(id))path.unshift(id);
 check(path[0]===start,"target not rooted at start");
 const rows=top.map(id=>({id,begin_us:begin.get(id),end_us:finish.get(id),slack_us:latest.has(id)?latest.get(id)-begin.get(id):null,feeds_target:latest.has(id)}));
 return {duration_us:finish.get(end),critical_path:path,rows};
}

function analyzeDag(doc){
 check(doc.schema==="leila.causal-closure.v1","unsupported DAG schema");
 check(Array.isArray(doc.edges)&&Array.isArray(doc.nodes),"missing graph");
 const target=num(doc.target_us,"target_us");check(target>0,"zero target");
 const observed=num(doc.observed_us,"observed_us");check(observed>0,"zero observed");
 const tolerance=num(doc.tolerance_us,"tolerance_us");
 const baseline=schedule(doc.nodes,doc.edges,doc.start,doc.end);
 const residual=observed-baseline.duration_us;
 let closureOk=Math.abs(residual)<=tolerance;
 // A fitted end time alone is not a proof. Compare every supplied exclusive span.
 const observedErrors=[];
 const rowById=new Map(baseline.rows.map(r=>[r.id,r]));
 for(const n of doc.nodes){
   if(n.observed_begin_us===undefined&&n.observed_end_us===undefined){closureOk=false;observedErrors.push({id:n.id,error:"unobserved"});continue}
   const a=num(n.observed_begin_us,"observed begin"),b=num(n.observed_end_us,"observed end");
   check(b>=a,"negative observed span");
   const row=rowById.get(n.id);
   const err=Math.max(Math.abs(a-row.begin_us),Math.abs(b-row.end_us));
   if(err>tolerance){closureOk=false;observedErrors.push({id:n.id,error_us:err})}
 }
 const unknownEdges=doc.edges.filter(e=>e.kind==="unknown").map(e=>e.id);
 const unclassifiedNodes=doc.nodes.filter(n=>!["title","compat","observer","unknown","boundary"].includes(n.category)||n.category==="unknown").map(n=>n.id);
 const experiments=[];
 for(const c of doc.counterfactuals??[]){
   string(c.id,"counterfactual id");string(c.basis,"counterfactual basis");
   const removals=new Set(c.remove_edges??[]);
   check(removals.size===(c.remove_edges??[]).length,"duplicate removed edge");
   for(const id of removals){const e=doc.edges.find(x=>x.id===id);check(e&&e.kind==="hypothesis","attempt to remove a required/unknown/nonexistent dependency "+id)}
   const edits=c.replace_duration_us??{};
   for(const [id,value] of Object.entries(edits)){const n=doc.nodes.find(x=>x.id===id);check(n&&["compat","observer"].includes(n.category)&&n.experimental_cost===true,"unapproved duration change "+id);num(value,id);check(value<=n.duration_us,"counterfactual increases duration "+id)}
   const extra=c.add_edges??[];check(extra.every(e=>e.kind==="required"),"replacement edges must be required");
   const result=schedule(doc.nodes.map(n=>Object.hasOwn(edits,n.id)?{...n,duration_us:edits[n.id]}:n),[...doc.edges.filter(e=>!removals.has(e.id)),...extra],doc.start,doc.end);
   experiments.push({id:c.id,basis:c.basis,duration_us:result.duration_us,saving_us:baseline.duration_us-result.duration_us,remaining_to_target_us:Math.max(0,result.duration_us-target),critical_path:result.critical_path,status:"model-only; no accepted runtime gain"});
 }
 return {schema:doc.schema,trace_identity:doc.trace_identity??null,baseline,observed_us:observed,residual_us:residual,closed_to_tolerance:closureOk,observedErrors,unknownEdges,unclassifiedNodes,eligible_for_causal_inference:closureOk&&!unknownEdges.length&&!unclassifiedNodes.length&&doc.coverage==="complete",experiments,warning:"Only explicitly proven dependency edges and exclusive durations are modeled. Counterfactuals are hypotheses, not gameplay or correctness claims."};
}

function parseCSV(s){
 const result=[];let row=[],field="",quoted=false,afterQuote=false;
 for(let i=0;i<s.length;i++){
   const c=s[i];if(quoted){if(c==='"'){if(s[i+1]==='"'){field+='"';i++}else{quoted=false;afterQuote=true}}else field+=c;continue}
   if(c==='"'&&!field&&!afterQuote){quoted=true;continue}
   if(c===","||c==="\n"||c==="\r"){row.push(field);field="";afterQuote=false;if(c!==","){if(c==="\r"&&s[i+1]==="\n")i++;if(row.some(x=>x!==""))result.push(row);row=[]}continue}
   check(!afterQuote,"invalid CSV trailing characters");field+=c
 }
 check(!quoted,"unterminated quoted CSV");if(field||row.length){row.push(field);result.push(row)}
 check(result.length>1,"empty CSV");const header=result.shift();header[0]=header[0].replace(/^\uFEFF/,"");check(new Set(header).size===header.length,"duplicate CSV columns");
 return result.map((r,i)=>{check(r.length===header.length,`CSV row ${i+2}: column count mismatch`);return Object.fromEntries(header.map((k,j)=>[k,r[j]]))})
}

function frameMetrics(rows,start,end){
 num(start,"start_ms");num(end,"end_ms");check(end>start,"invalid measurement interval");
 const required=["host_row","elapsed_ms","frame_ms","title_presents","draws","dispatches","dropped","pipe_made","pipe_loaded","shader_misses","present_status"];
 const parse=(r,k)=>{check(r[k]!==undefined&&r[k]!==null&&String(r[k]).trim()!=="","missing "+k);return num(Number(r[k]),k)};
 const selected=rows.filter(r=>{const t=parse(r,"elapsed_ms");return t>start&&t<=end}).map(r=>Object.fromEntries(required.concat(["title_interval_ms"]).map(k=>[k,parse(r,k)])));
 check(selected.length>=2,"insufficient rows");
 for(let i=0;i<selected.length;i++){const r=selected[i];check(Number.isSafeInteger(r.host_row)&&Number.isSafeInteger(r.title_presents),"non-integer identity/count");check(r.frame_ms>0,"zero frame interval");if(i){const p=selected[i-1];check(r.host_row===p.host_row+1,"lost, duplicate or out-of-order host rows");check(Math.abs((r.elapsed_ms-p.elapsed_ms)-r.frame_ms)<=0.02,"interval/elapsed mismatch")}}
 const complete=selected.filter(r=>r.elapsed_ms-r.frame_ms>=start-0.002);
 check(complete.length>=2,"no complete intervals");
 const sum=k=>complete.reduce((n,r)=>n+r[k],0);
 const elapsed=sum("frame_ms"),present=sum("title_presents");
 check(present>0,"no title presents");
 const singles=complete.filter(r=>r.title_presents===1&&r.title_interval_ms>0).map(r=>r.title_interval_ms);
 const titleIntervalCoverage=singles.length/present;
 const titleRank=Math.ceil(.95*present),missing=present-singles.length,sortedSingles=singles.slice().sort((a,b)=>a-b);
 const bounds={lower_ms:titleRank<=missing?0:sortedSingles[titleRank-missing-1],upper_ms:titleRank>singles.length?null:sortedSingles[titleRank-1]};
 const failed=complete.filter(r=>r.present_status!==0&&r.present_status!==1).length;
 return {window_requested_ms:[start,end],covered_ms:elapsed,coverage:elapsed/(end-start),title_presents:present,host_rows:complete.length,title_fps:1000*present/elapsed,host_fps:1000*complete.length/elapsed,mean_title_cadence_ms:elapsed/present,host_interval_p95_ms:pct(complete.map(r=>r.frame_ms),.95),title_interval_p95_ms:missing===0?pct(singles,.95):null,title_interval_p95_bounds:bounds,title_interval_singleton_coverage:titleIntervalCoverage,draws_per_title:sum("draws")/present,dispatches_per_title:sum("dispatches")/present,dropped:sum("dropped"),pipe_made:sum("pipe_made"),pipe_loaded:sum("pipe_loaded"),shader_misses:sum("shader_misses"),nonpresent_success_or_failure_rows:failed,warning:"Title throughput uses title_presents deltas; host intervals include internal presents. Title percentile only with complete singleton coverage; null upper bound means unbounded from recorded individual intervals. Window-edge intervals may span outside the selected window."};
}

function assessPair(a,b,limits){
 const reasons=[],keys=["workload_id","game_sha256","driver_id","adapter_id","settings_sha256","input_trace_sha256"];
 for(const k of keys){if(!a.meta[k]||a.meta[k]!==b.meta[k])reasons.push("unmatched "+k)}
 for(const x of [a,b]){
   for(const k of ["exe_sha256","engine_tree","source_commit"]){if(!x.meta[k])reasons.push("missing provenance "+k)}
   for(const k of ["nofg","cache_warm","clean_exit","correctness_pass","no_concurrent_build"])if(x.meta[k]!==true)reasons.push("gate "+k);
   const m=x.metrics;if(m.coverage<limits.minCoverage)reasons.push("incomplete window");
   if(m.covered_ms<limits.minWindowMs)reasons.push("short window");
   if(m.dropped||m.shader_misses||m.pipe_made||m.pipe_loaded||m.nonpresent_success_or_failure_rows)reasons.push("non-equivalent or cold work");
 }
 for(const k of ["draws_per_title","dispatches_per_title"]){const av=a.metrics[k],bv=b.metrics[k];if(Math.abs(bv-av)>limits.workTolerance*Math.max(av,bv,1))reasons.push("work count differs: "+k)}
 const saved=a.metrics.mean_title_cadence_ms-b.metrics.mean_title_cadence_ms;
 return {accepted:reasons.length===0,reasons:[...new Set(reasons)],baseline_fps:a.metrics.title_fps,candidate_fps:b.metrics.title_fps,saving_ms:saved,speedup:b.metrics.title_fps/a.metrics.title_fps,warning:"Receipt assertions are operator-supplied; verify hashes, visual/semantic tests, camera and scene match separately. Counts alone do not prove equivalent work."};
}

function summarizeTimeline(doc,start,end){
 check(Array.isArray(doc.traceEvents),"expected Leila Chrome traceEvents");
 num(start,"start_us");num(end,"end_us");check(end>start,"invalid trace range");
 const names=new Map(),groups=new Map(),gpu=[],frames=[];
 for(const e of doc.traceEvents){if(e.ph==="M"&&e.name==="thread_name")names.set(String(e.tid),e.args?.name??String(e.tid))}
 for(const e of doc.traceEvents){
   if(e.ph==="i"&&e.name==="a frame ends"&&e.ts>=start&&e.ts<=end)frames.push(e.ts);
   if(e.ph!=="X")continue;const a=num(e.ts,"trace timestamp"),b=a+num(e.dur,"trace duration");const lo=Math.max(start,a),hi=Math.min(end,b);if(hi<=lo)continue;
   const tid=String(e.tid);
   if(tid==="0"){gpu.push([lo,hi]);continue}
   const key=tid+"|"+(e.cat==="wait"?"wait":"other");if(!groups.has(key))groups.set(key,[]);groups.get(key).push([lo,hi]);
 }
 const threads=[];for(const tid of new Set([...groups.keys()].map(k=>k.split("|")[0]))){const wait=union(groups.get(tid+"|wait")??[]),other=union(groups.get(tid+"|other")??[]),both=union([...wait.intervals,...other.intervals]);threads.push({tid,name:names.get(tid)??tid,wait_union_us:wait.us,other_span_union_us:other.us,covered_union_us:both.us,overlap_us:wait.us+other.us-both.us,unobserved_us:end-start-both.us})}
 return {window_us:[start,end],frame_markers:frames.sort((a,b)=>a-b),gpu_submission_span_union_us:union(gpu).us,threads:threads.sort((a,b)=>b.wait_union_us-a.wait_union_us),warning:"Timeline's card spans are instrumented submission spans, not independent GPU active cycles. Chrome export omits raw wake identity. This report is triage only, not a causal DAG or exclusive CPU execution."};
}

function planScopes(doc){
 check(doc.schema==="leila.scope-proof.v1"&&Array.isArray(doc.scopes),"invalid scope schema");
 const reasons=[],groups=[],seen=new Set();
 const hard=["fence","memory_wait","cpu_visibility","descriptor_change","tile_mapping","alias_activation","texture","implicit_state","query","present","external","unknown"];
 const validate=s=>{
   string(s.id,"scope id");check(!seen.has(s.id),"duplicate scope id");seen.add(s.id);string(s.queue,"queue");
   check(Array.isArray(s.accesses),"missing accesses");check(Array.isArray(s.boundary_before),"missing boundary evidence");
   check(s.boundary_before.every(x=>hard.includes(x)),"unknown boundary kind");
   const why=[];
   for(const f of ["closed","owned","complete_footprint","explicit_states","no_intermediate_observer","buffer_only","no_hidden_access"])if(s[f]!==true)why.push("missing "+f);
   if(!s.accesses.length)why.push("empty footprint");
   for(const a of s.accesses){string(a.allocation,"allocation");string(a.generation,"generation");string(a.resource,"resource");string(a.state,"state");check(["R","W","RW"].includes(a.mode),"invalid access mode");check(Number.isSafeInteger(a.offset)&&Number.isSafeInteger(a.length)&&a.offset>=0&&a.length>0&&Number.isSafeInteger(a.offset+a.length),"bad byte range")}
   return why;
 };
 function conflict(a,b){
   if(a.resource===b.resource&&(a.allocation!==b.allocation||a.generation!==b.generation))return "resource identity conflict";
   if(a.allocation!==b.allocation)return null;
   if(a.generation!==b.generation)return "allocation generation change";
   if(a.resource===b.resource&&a.state!==b.state)return "native resource state mismatch";
   const overlaps=a.offset<b.offset+b.length&&b.offset<a.offset+a.length;
   if(!overlaps)return null;
   if(a.resource!==b.resource)return "physical alias activation required";
   if(a.mode!=="R"||b.mode!=="R")return "overlapping write dependency";
   return null;
 }
 let active=null;
 for(const s of doc.scopes){const own=validate(s);let why=own.slice();
   if(active){
     if(active.queue!==s.queue)why.push("different physical queue");
     if(s.boundary_before.length)why.push(...s.boundary_before.map(x=>"boundary "+x));
     if(!active.eligible)why.push("previous scope uncertified");
     if(active.scopes.length>=32)why.push("bounded group size");
     for(const a of active.accesses)for(const b of s.accesses){const c=conflict(a,b);if(c)why.push(c)}
   }
   if(!active||why.length){if(active)groups.push(active.scopes);if(active&&why.length)reasons.push({before:s.id,why:[...new Set(why)]});active={queue:s.queue,scopes:[s.id],accesses:s.accesses.slice(),eligible:own.length===0}}
   else{active.scopes.push(s.id);active.accesses.push(...s.accesses)}
 }
 if(active)groups.push(active.scopes);
 return {groups,original_scope_count:doc.scopes.length,planned_scope_count:groups.length,rejections:reasons,warning:"A conservative offline eligibility oracle, not an authorization to batch arbitrary game command lists. All footprint, state, ownership, boundary and visibility assertions must come from verified runtime contracts."};
}

function selfTest(){
 let count=0;const eq=(a,b,m)=>{check(JSON.stringify(a)===JSON.stringify(b),m);count++};
 const throws=(f,m)=>{let t=false;try{f()}catch(e){t=true}check(t,m);count++};
 eq(union([[0,10],[1,2],[10,20],[30,32]]).us,22,"union overlap/adjacency");
 const n=(id,d,a,category="compat",experimental_cost=false)=>({id,duration_us:d,observed_begin_us:a,observed_end_us:a+d,category,experimental_cost});
 const e=(id,from,to,kind="required")=>({id,from,to,kind,basis:"synthetic fixture"});
 const graph={schema:"leila.causal-closure.v1",coverage:"complete",start:"start",end:"end",observed_us:36,target_us:16,tolerance_us:0,nodes:[n("start",0,0,"boundary"),n("gpu",12,0,"title"),n("landing",10,12),n("prepare",4,22),n("render",10,26,"title"),n("end",0,36,"boundary")],edges:[e("a","start","gpu"),e("b","gpu","landing"),e("c","landing","prepare","hypothesis"),e("d","gpu","prepare"),e("e","prepare","render"),e("f","render","end"),e("g","landing","end")],counterfactuals:[{id:"native-fence",basis:"fixture",remove_edges:["c"]}]};
 let r=analyzeDag(graph);eq(r.baseline.duration_us,36,"baseline critical path");eq(r.experiments[0].duration_us,26,"parallel landing");eq(r.eligible_for_causal_inference,true,"closed fixture");
 throws(()=>analyzeDag({...graph,counterfactuals:[{id:"bad",basis:"test",remove_edges:["b"]}]}),"required dependency preserved");
 throws(()=>analyzeDag({...graph,edges:[...graph.edges,e("cycle","render","gpu")]}),"cycle rejected");
 eq(analyzeDag({...graph,observed_us:40}).eligible_for_causal_inference,false,"nonclosure");
 eq(analyzeDag({...graph,nodes:graph.nodes.map(x=>x.id==="gpu"?{...x,observed_begin_us:1}:x)}).eligible_for_causal_inference,false,"span mismatch");
 const csv="host_row,elapsed_ms,frame_ms,title_presents,draws,dispatches,dropped,pipe_made,pipe_loaded,shader_misses,present_status,title_interval_ms\r\n1,10,10,0,0,0,0,0,0,0,0,0\r\n2,20,10,1,100,20,0,0,0,0,0,20\r\n3,30,10,0,0,0,0,0,0,0,0,0\r\n4,40,10,1,100,20,0,0,0,0,0,20\r\n";
 const rows=parseCSV(csv),m=frameMetrics(rows,0,40);
 eq(m.title_fps,50,"real not host FPS");eq(m.host_fps,100,"host fps");eq(m.title_interval_p95_ms,20,"title p95");throws(()=>frameMetrics([rows[0],rows[2],rows[3]],0,40),"row gap");
 eq(parseCSV('a,b\n"x,y","z""q"')[0],{a:"x,y",b:'z"q'},"CSV quoting");
 const scope=(id,a,opts={})=>({id,queue:"direct",closed:true,owned:true,complete_footprint:true,explicit_states:true,no_intermediate_observer:true,buffer_only:true,no_hidden_access:true,boundary_before:[],accesses:[{allocation:"heap",generation:"1",resource:"native",state:"UAV",offset:a,length:16,mode:"W"}],...opts});
 let q=planScopes({schema:"leila.scope-proof.v1",scopes:[scope("A",0),scope("B",32),scope("C",0),scope("D",64,{boundary_before:["fence"]}),scope("E",96,{no_hidden_access:false})]});
 eq(q.groups,[["A","B"],["C"],["D"],["E"]],"all pending footprints and hard boundaries");
 const alias=scope("B",0);alias.accesses[0].resource="alias";eq(planScopes({schema:"leila.scope-proof.v1",scopes:[scope("A",0),alias]}).groups,[["A"],["B"]],"physical alias rejection");
 const rewind=scope("B",32);rewind.accesses[0].generation="2";eq(planScopes({schema:"leila.scope-proof.v1",scopes:[scope("A",0),rewind]}).groups,[["A"],["B"]],"ABA rejection");
 const t=summarizeTimeline({traceEvents:[{ph:"X",tid:0,ts:0,dur:10},{ph:"X",tid:0,ts:5,dur:10},{ph:"X",tid:1,ts:0,dur:10,cat:"wait"},{ph:"X",tid:1,ts:5,dur:10,cat:"Span"}]},0,20);
 eq(t.gpu_submission_span_union_us,15,"GPU overlap union");eq(t.threads[0].overlap_us,5,"wait nested");
 return {passed:count};
}

if(require.main===module){
 const fs=require("node:fs"),path=require("node:path");
 const read=p=>JSON.parse(fs.readFileSync(p,"utf8").replace(/^\uFEFF/,""));
 const args=process.argv.slice(2);
 try {
   let out;
   if(args[0]==="self-test")out=selfTest();
   else if(args[0]==="dag"&&args.length===2)out=analyzeDag(read(args[1]));
   else if(args[0]==="scopes"&&args.length===2)out=planScopes(read(args[1]));
   else if(args[0]==="timeline"&&args.length===4)out=summarizeTimeline(read(args[1]),Number(args[2]),Number(args[3]));
   else if(args[0]==="frames"&&args.length>=4)out=frameMetrics(args.slice(3).flatMap(p=>parseCSV(fs.readFileSync(p,"utf8"))),Number(args[1]),Number(args[2]));
   else if(args[0]==="compare"&&args.length===2){
     const file=path.resolve(args[1]),manifest=read(file);
     check(manifest.schema==="leila.paired-bench.v1","bad comparison schema");
     check(Array.isArray(manifest.pairs)&&manifest.pairs.length>=2,"at least two matched pairs required");
     const limits={minCoverage:.98,minWindowMs:30000,workTolerance:.05};
     const load=x=>({meta:x.meta,metrics:frameMetrics(x.csv.map(p=>path.resolve(path.dirname(file),p)).flatMap(p=>parseCSV(fs.readFileSync(p,"utf8"))),x.start_ms,x.end_ms)});
     out={pairs:manifest.pairs.map(x=>assessPair(load(x.baseline),load(x.candidate),limits))};
     out.all_pairs_pass=out.pairs.every(x=>x.accepted);
     out.median_saving_ms=out.all_pairs_pass?pct(out.pairs.map(x=>x.saving_ms),.5):null;
   }else throw Error("usage: node closure.cjs self-test | dag FILE | scopes FILE | timeline FILE START_US END_US | frames START_MS END_MS CSV... | compare MANIFEST");
   console.log(JSON.stringify(out,null,2));
   if(out.all_pairs_pass===false)process.exitCode=2;
 }catch(e){console.error(e.message);process.exitCode=1}
}
module.exports={analyzeDag,parseCSV,frameMetrics,assessPair,summarizeTimeline,planScopes,selfTest};
