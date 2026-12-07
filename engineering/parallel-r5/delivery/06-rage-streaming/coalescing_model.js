"use strict";
// Abstract policy oracle: ASCII toy data, not a production codec or storage API.
function readModel(f, policy="safe") {
  const out={}, req=f.requests, files=f.files; let reads=0, bytes=0;
  function issue(r, start, end, short=false) {
    reads++; let data=files[r.file+"@"+r.gen]; if(data===undefined)throw Error("missing file version");
    let v=data.slice(start,end);if(short)v=v.slice(0,Math.max(0,v.length-1)); bytes+=v.length;return v;
  }
  function emit(r,v) {if(r.cancelled&&policy!=="ignore_cancel") {out[r.id]="cancelled";return;}out[r.id]=v.length!==r.len?"short":r.codec+":"+v;}
  for(let i=0;i<req.length;) {
    const r=req[i]; if(r.cancelled&&policy!=="ignore_cancel"){out[r.id]="cancelled";i++;continue;}
    const s=req[i+1]; const safeInt=n=>Number.isSafeInteger(n)&&n>=0;
    const eligible=s&&!s.cancelled&&r.immutable&&s.immutable&&!r.dep&&!s.dep&&r.file===s.file&&(r.gen===s.gen||policy==="handle_only")&&safeInt(r.off)&&safeInt(r.len)&&safeInt(s.off)&&safeInt(s.len)&&safeInt(r.off+r.len)&&safeInt(s.off+s.len)&&r.off+r.len===s.off&&s.off+s.len-r.off<=f.limit;
    if(!eligible){emit(r,issue(r,r.off,r.off+r.len));i++;continue;}
    const v=issue(r,r.off,s.off+s.len,!!f.shortMerged);
    if(v.length!==r.len+s.len&&policy!=="publish_short"){emit(r,issue(r,r.off,r.off+r.len));emit(s,issue(s,s.off,s.off+s.len));}
    else if(policy==="merge_codec"){out[r.id]=r.codec+":"+v;out[s.id]=r.codec+":"+v;}
    else {emit(r,v.slice(0,r.len));emit(s,v.slice(r.len,r.len+s.len));}
    i+=2;
  }
  return {out,reads,bytes};
}

function prefetchModel(f,policy="safe"){let cache=0,admitted=[],visible=[],notices=[];for(const p of f.prefetch){if(p.immutable&&cache+p.bytes<=f.budget-(policy==="prefetch_starve"?0:f.reserve)){cache+=p.bytes;admitted.push(p.id);if(policy==="prefetch_publish"){visible.push(p.id);notices.push(p.id);}}}return {admitted,cache,demandFits:cache+f.demand<=f.budget,visible,notices};}

function retirementModel(f,policy="safe"){let requirements=f.uses; if(policy==="last_fence")requirements=requirements.slice(-1);return requirements.every(x=>(f.completed[x.queue]??-1)>=x.fence)&&f.kernelDone&&!f.unsubmittedOwner;}

function evaluate(f,policy="safe"){if(f.kind==="read")return readModel(f,policy);if(f.kind==="prefetch")return prefetchModel(f,policy);if(f.kind==="retire")return retirementModel(f,policy);throw Error("unknown kind");}

function same(a,b){return JSON.stringify(a)===JSON.stringify(b);}

function run(fixtures){return fixtures.map(f=>{const actual=evaluate(f), pass=same(actual,f.expected);const adverse=f.bad?evaluate(f,f.bad):null;return {id:f.id,pass,actual,expected:f.expected,adversePolicy:f.bad??null,adverseRejected:f.bad?!same(adverse,f.expected):null,adverse};});}
const fixtures=require("./supplemental-fixtures.json");
const results=run(fixtures);
console.log(JSON.stringify({results},null,2));
if(results.length!==10||results.some(r=>!r.pass||r.adverseRejected===false)) process.exitCode=1;
