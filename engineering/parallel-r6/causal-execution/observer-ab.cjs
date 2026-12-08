"use strict";
// Create a bounded ABBA experiment for the already-existing local R6 harness.
const fs=require("node:fs"),path=require("node:path"),crypto=require("node:crypto");
const coarse=["NOFG","LEILA_CARD_METER=1","LEILA_CARD_METER_SAMPLED=0","LEILA_CARD_METER_PIPELINES=0","LEILA_CARD_METER_PIXELS=0","LEILA_CARD_TIMES=0"];
const off=coarse.map(s=>s==="LEILA_CARD_METER=1"?"LEILA_CARD_METER=0":s);
const readText=p=>{const b=fs.readFileSync(p);return b[0]===255&&b[1]===254?b.subarray(2).toString("utf16le"):b.toString("utf8").replace(/^\uFEFF/,"")};
function requireOk(ok,msg){if(!ok)throw Error(msg)}
function switches(log){
 const line=log.split(/\r?\n/).find(l=>l.includes("switches:"));
 requireOk(line,"no effective switches receipt in log");
 const result=new Map();
 for(const m of line.matchAll(/(?:^|\s)(LEILA_[A-Z0-9_]+)=([^\s]*)/g)){
  requireOk(!result.has(m[1]),"duplicate switch "+m[1]);result.set(m[1],m[2])
 }
 return result;
}
function compare(log,arm){
 requireOk(["coarse","off"].includes(arm),"arm must be coarse/off");
 const found=switches(log),expected=arm==="coarse"?coarse:off;
 for(const s of expected.filter(x=>x.includes("="))){const [k,v]=s.split("=");requireOk(found.get(k)===v,"effective "+k+" differs or absent")}
 return {arm,verified_meter_switches:true,warning:"NOFG, actual renderer/provider activation, scene and other settings still need run receipt verification."}
}
async function sha(p){const h=crypto.createHash("sha256");for await(const b of fs.createReadStream(p))h.update(b);return h.digest("hex")}
async function main(){
 const a=process.argv.slice(2);
 if(a[0]==="check"&&a.length===3){console.log(JSON.stringify(compare(readText(a[1]),a[2]),null,2));return}
 requireOk(a[0]==="create"&&a.length===4,"usage: node observer-ab.cjs create EXE WARM_CACHE NEW_PLAN | check LAUNCH_LOG coarse|off");
 const exe=fs.realpathSync(a[1]),cache=fs.realpathSync(a[2]),out=path.resolve(a[3]);
 requireOk(fs.statSync(exe).isFile()&&fs.statSync(cache).isDirectory(),"exe/cache missing");
 for(const p of [exe,cache,out])requireOk(!/[\r\n|;]/.test(p),"unsupported delimiter in path");
 const tag=Date.now().toString(36);
 const arms=["coarse","off","off","coarse"];
 const lines=arms.map((arm,i)=>["scope-"+tag+"-"+(i+1)+"-"+arm,exe,(arm==="coarse"?coarse:off).join(";"),cache].join("|"));
 const receipt={schema:1,exe_sha256:await sha(exe),exe,cache,created_utc:new Date().toISOString(),arms,flags:{coarse,off},note:"Generate only; run existing series.ps1 after verifying local plan grammar. Reuse SAME warmed cache. Do not overlap any build or GPU workload."};
 fs.writeFileSync(out,lines.join("\n")+"\n",{flag:"wx"});fs.writeFileSync(out+".json",JSON.stringify(receipt,null,2)+"\n",{flag:"wx"});
 console.log(JSON.stringify(receipt,null,2))
}
if(require.main===module)main().catch(e=>{console.error(e.message);process.exitCode=1});
module.exports={switches,compare};
