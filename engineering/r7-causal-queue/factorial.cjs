"use strict";
// Paired, proof-aware analysis of the native queue lab output.
function requireValue(v,message){if(!v)throw Error(message)}

function median(xs){const a=xs.slice().sort((x,y)=>x-y),n=a.length;requireValue(n>0,"empty sample");return n%2?a[(n-1)/2]:(a[n/2-1]+a[n/2])/2}

function quantile(xs,p){const a=xs.slice().sort((x,y)=>x-y);return a[Math.max(0,Math.min(a.length-1,Math.ceil(a.length*p)-1))]}

function paired(xs){
  let state=0x7b3e19a1;
  function next(){state^=state<<13;state^=state>>>17;state^=state<<5;return (state>>>0)/4294967296}
  const res=[];if(xs.length>=8){for(let i=0;i<4096;i++){const sample=xs.map(()=>xs[Math.floor(next()*xs.length)]);res.push(median(sample))}}
  return {n:xs.length,median_ms:median(xs),p10_ms:quantile(xs,.1),p90_ms:quantile(xs,.9),positive_rounds:xs.filter(x=>x>0).length,negative_rounds:xs.filter(x=>x<0).length,descriptive_bootstrap_95_ms:res.length?[quantile(res,.025),quantile(res,.975)]:null}
}

function summarize(text,performance=true){
  const lines=text.replace(/^\uFEFF/,"").trimEnd().split(/\r?\n/);const keys=lines.shift().split(",");
  const required=["round","mode","group_size","per_list_meter","lists","words","iterations","record_ms","cpu_submit_ms","gpu_envelope_ms","wall_ms","per_list_sum_ms","verified_words","warp","debug"];
  requireValue(keys.join(",")===required.join(","),"unexpected native lab CSV format");
  const rounds=new Map();let identity=null;
  for(const line of lines){
    if(!line.trim())continue;const fields=line.split(",");requireValue(fields.length===keys.length&&fields.every(v=>v.trim()!==""),"partial row");
    const r=Object.fromEntries(keys.map((k,i)=>[k,Number(fields[i])]));
    requireValue(Object.values(r).every(Number.isFinite),"nonfinite result");
    requireValue(Object.values(r).every(x=>x>=0),"negative result");
    for(const k of ["round","mode","lists","words","iterations","verified_words","group_size","per_list_meter","warp","debug"])requireValue(Number.isSafeInteger(r[k]),"noninteger "+k);
    requireValue(r.mode<=3&&r.lists>=2&&r.words>0&&r.iterations>0&&[0,1].includes(r.warp)&&[0,1].includes(r.debug),"bad mode/dimensions");
    requireValue(r.group_size===((r.mode&1)?r.lists:1)&&r.per_list_meter===((r.mode&2)?1:0),"wrong factorial mode");
    requireValue(r.verified_words===r.lists*r.words,"output oracle incomplete");
    requireValue(r.gpu_envelope_ms<=r.wall_ms+0.25,"GPU envelope exceeds wall time; clocks/results suspect");
    requireValue(!performance||(!r.warp&&!r.debug),"debug/WARP is correctness-only, not performance acceptance");
    const id=[r.lists,r.words,r.iterations,r.warp,r.debug].join(":");requireValue(identity===null||id===identity,"mixed workload or adapter mode");identity=id;
    const a=rounds.get(r.round)||new Map();requireValue(!a.has(r.mode),"duplicate mode within round");a.set(r.mode,r);rounds.set(r.round,a)
  }
  requireValue(rounds.size>=4,"at least four complete crossover rounds required");
  const ordered=[...rounds.entries()].sort((a,b)=>a[0]-b[0]);
  for(let i=0;i<ordered.length;i++)requireValue(ordered[i][0]===i&&ordered[i][1].size===4,"incomplete or missing crossover round");
  const effects={};for(const metric of ["record_ms","cpu_submit_ms","gpu_envelope_ms","wall_ms"]){
    const all=ordered.map(([,a])=>[0,1,2,3].map(m=>a.get(m)[metric]));
    effects[metric]={
      modes_median_ms:[0,1,2,3].map(m=>median(all.map(a=>a[m]))),
      batch_saving_unmetered:paired(all.map(a=>a[0]-a[1])),
      batch_saving_metered:paired(all.map(a=>a[2]-a[3])),
      meter_cost_separate:paired(all.map(a=>a[2]-a[0])),
      meter_cost_batched:paired(all.map(a=>a[3]-a[1])),
      interaction:paired(all.map(a=>(a[2]-a[3])-(a[0]-a[1])))
    }
  }
  return {rounds:rounds.size,workload_key:identity,performance_eligible:performance,effects,qualification:"Paired differences from the same verified synthetic workload; positive saving means reduced duration. Bootstrap is descriptive, not proof of independence or a title FPS prediction. Outer timestamps remain in all modes. Run multiple loads and independent sessions. Never add effects as independent frame-time gains."}
}

function tests(){
 const head="round,mode,group_size,per_list_meter,lists,words,iterations,record_ms,cpu_submit_ms,gpu_envelope_ms,wall_ms,per_list_sum_ms,verified_words,warp,debug";
 let rows=[];for(let r=0;r<8;r++)for(let m=0;m<4;m++){const t=[10,7,14,10][m];rows.push([r,m,(m&1)?8:1,(m&2)?1:0,8,64,4,2,1,t,t+1,(m&2)?t:0,512,0,0].join(","))}
 const input=[head,...rows].join("\n");const s=summarize(input);
 requireValue(s.effects.gpu_envelope_ms.batch_saving_unmetered.median_ms===3,"batch effect");
 requireValue(s.effects.gpu_envelope_ms.meter_cost_separate.median_ms===4,"observer effect");
 requireValue(s.effects.gpu_envelope_ms.interaction.median_ms===1,"interaction");
 requireValue(s.effects.gpu_envelope_ms.meter_cost_separate.descriptive_bootstrap_95_ms[0]===4,"bootstrap");
 let n=4;for(const bad of [[head,...rows.slice(1)].join("\n"),input.replace(",512,0,0",",511,0,0"),input.replace(",512,0,0",",512,1,0"),[head,...rows,rows[0]].join("\n")]){
   let failed=false;try{summarize(bad)}catch(e){failed=true}requireValue(failed,"bad result accepted");n++
 }
 return {passed:n,failed:0}
}
if(require.main===module){try{const fs=require("node:fs");const a=process.argv.slice(2);const out=a[0]==="--self-test"?tests():summarize(fs.readFileSync(a[0],"utf8"),!a.includes("--correctness-only"));console.log(JSON.stringify(out,null,2));}catch(e){console.error(e.message);process.exitCode=1;}}
module.exports={summarize,tests};
