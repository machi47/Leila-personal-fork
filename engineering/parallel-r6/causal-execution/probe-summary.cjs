"use strict";
function probeCheck(x,m){if(!x)throw Error(m)}

function median(a){const b=a.slice().sort((x,y)=>x-y),n=b.length;return n%2?b[(n-1)/2]:(b[n/2-1]+b[n/2])/2}

function summarizeProbe(rows){
 const arms=["scope|split|none","scope|split|inline","scope|split|deferred","scope|batch|none","scope|batch|inline","scope|batch|deferred","handoff|cpu_wait|none","handoff|gpu_wait|none"];
 const byRep=new Map(),seen=new Set();
 for(const r of rows){
  const arm=[r.test,r.execution,r.meter].join("|");probeCheck(arms.includes(arm),"unknown arm");
  const rep=Number(r.rep),n=Number(r.lists),rounds=Number(r.rounds),wall=Number(r.fence_wall_us),submit=Number(r.submit_us);
  probeCheck(Number.isSafeInteger(rep)&&rep>0&&Number.isSafeInteger(n)&&n>0&&Number.isSafeInteger(rounds)&&rounds>0&&String(r.correct)==="1","invalid or non-parity row");
  probeCheck(Number.isFinite(wall)&&wall>0&&Number.isFinite(submit)&&submit>=0&&submit<=wall,"invalid timing");
  const gpu=r.test==="scope"?Number(r.gpu_span_us):null;probeCheck(gpu===null||(String(r.gpu_span_us).trim()!==""&&Number.isFinite(gpu)&&gpu>=0),"invalid GPU timing");
  const k=rep+"|"+arm;probeCheck(!seen.has(k),"duplicate arm/repetition");seen.add(k);
  if(!byRep.has(rep))byRep.set(rep,new Map());byRep.get(rep).set(arm,{wall,submit,gpu,n,rounds})
 }
 probeCheck(byRep.size>=2,"need >=2 complete repeats");
 let geometry=null;
 for(const a of byRep.values()){
  probeCheck(a.size===8,"missing paired arm");
  const scope=a.get(arms[0]),handoff=a.get(arms[6]);
  const current=[scope.n,scope.rounds,handoff.rounds];if(!geometry)geometry=current;
  probeCheck(JSON.stringify(geometry)===JSON.stringify(current),"workload changed across repeats");
  for(const k of arms)probeCheck(a.get(k).rounds===scope.rounds&&a.get(k).n===(k.startsWith("scope")?scope.n:1),"workload mismatch");
 }
 const contrasts=[
  ["inline meter cost, split","scope|split|inline","scope|split|none"],
  ["inline meter cost, batched","scope|batch|inline","scope|batch|none"],
  ["defer resolves, split","scope|split|inline","scope|split|deferred"],
  ["defer resolves, batched","scope|batch|inline","scope|batch|deferred"],
  ["fuse independent scopes, no meter","scope|split|none","scope|batch|none"],
  ["fuse independent scopes, deferred meter","scope|split|deferred","scope|batch|deferred"],
  ["native fence handoff","handoff|cpu_wait|none","handoff|gpu_wait|none"]
 ];
 return {repeats:byRep.size,geometry,arms:arms.map(arm=>({arm,median_wall_us:median([...byRep.values()].map(a=>a.get(arm).wall)),median_submit_us:median([...byRep.values()].map(a=>a.get(arm).submit)),median_gpu_us:arm.startsWith("scope")?median([...byRep.values()].map(a=>a.get(arm).gpu)):null})),contrasts:contrasts.map(([name,before,after])=>{const d=[...byRep.values()].map(a=>a.get(before).wall-a.get(after).wall);return {name,before,after,median_saved_wall_us:median(d),min_saved_wall_us:Math.min(...d),max_saved_wall_us:Math.max(...d),positive_repeats:d.filter(v=>v>0).length,total_repeats:d.length}}),warning:"Synthetic equivalent-work native probe only; do not multiply these numbers by game command counts or claim game FPS."};
}

function probeTests(){
 const a=[];for(let r=1;r<=3;r++){for(const execution of ["split","batch"])for(const meter of ["none","inline","deferred"]){const wall=100+(execution==="split"?20:0)+(meter==="inline"?30:meter==="deferred"?8:0)+r;a.push({test:"scope",rep:r,execution,meter,lists:256,rounds:128,correct:"1",submit_us:10,fence_wall_us:wall,gpu_span_us:wall-5})}for(const execution of ["cpu_wait","gpu_wait"])a.push({test:"handoff",rep:r,execution,meter:"none",lists:1,rounds:128,correct:"1",submit_us:10,fence_wall_us:execution==="cpu_wait"?60:40,gpu_span_us:""})}
 const s=summarizeProbe(a);probeCheck(s.contrasts[0].median_saved_wall_us===30,"inline cost");probeCheck(s.contrasts[2].median_saved_wall_us===22,"deferred gain");probeCheck(s.contrasts[4].median_saved_wall_us===20,"batch gain");probeCheck(s.contrasts[6].median_saved_wall_us===20,"native handoff");
 let failures=0;for(const b of [a.slice(1),[...a,a[0]],a.map((r,i)=>i===0?{...r,correct:0}:r),a.map((r,i)=>i===0?{...r,rounds:127}:r)])try{summarizeProbe(b)}catch{failures++}
 probeCheck(failures===4,"invalid arms accepted");return {passed:8}
}
if(require.main===module){
 try{const a=process.argv.slice(2);const out=a[0]==="self-test"?probeTests():summarizeProbe(require("./closure.cjs").parseCSV(require("node:fs").readFileSync(a[0],"utf8")));console.log(JSON.stringify(out,null,2))}catch(e){console.error(e.message);process.exitCode=1}
}
module.exports={summarizeProbe,probeTests};
