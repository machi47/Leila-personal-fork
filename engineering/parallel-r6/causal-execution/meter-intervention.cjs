"use strict";
// Observer-cost intervention, not a substitute for the proposed fence-owned meter.
const fs=require("node:fs"),path=require("node:path"),cp=require("node:child_process");
const target="6d51a29e6130eea2eba23d992533f16fc91144a1";
const rel="crates/leila-gpu/src/cardmeter.rs";
const before='        None => true,\n    })\n}\n\nfn make() -> Option<Meter> {';
const after='        None => std::env::var_os("LEILA_CARD_TIMES").is_some_and(|v| v == "1")\n            || std::env::var_os("LEILA_CARD_METER_PIPELINES").is_some_and(|v| v == "1")\n            || std::env::var_os("LEILA_CARD_METER_PIXELS").is_some_and(|v| v == "1"),\n    })\n}\n\nfn make() -> Option<Meter> {';
function patch(s){const crlf=s.includes("\r\n");const a=crlf?before.replaceAll("\n","\r\n"):before;const b=crlf?after.replaceAll("\n","\r\n"):after;if(s.split(a).length!==2)throw Error("source anchor mismatch: inspect actual cardmeter implementation; no changes made");return s.replace(a,b)}
function git(root,...args){return cp.execFileSync("git",["-C",root,...args],{encoding:"utf8",stdio:["ignore","pipe","pipe"]}).trim()}
if(require.main===module){
 try{
  const [root,mode]=process.argv.slice(2);
  if(!root||!["--check","--apply"].includes(mode))throw Error("usage: node meter-intervention.cjs ENGINE_WORKTREE --check|--apply");
  const work=path.resolve(root),top=path.resolve(git(work,"rev-parse","--show-toplevel"));
  if(top.toLowerCase()!==work.toLowerCase())throw Error("specify the exact engine repository root");
  if(git(work,"rev-parse","HEAD^{tree}")!==target)throw Error("engine tree differs from frozen r6-m1d; reconcile forward, never reset local work");
  if(git(work,"status","--porcelain"))throw Error("dirty worktree; create a dedicated clean experimental worktree");
  const file=path.join(work,rel);const original=fs.readFileSync(file,"utf8"),changed=patch(original);
  if(mode==="--apply"){
   fs.writeFileSync(file,changed,{encoding:"utf8"});
   const changedFiles=git(work,"diff","--name-only");if(changedFiles!==rel)throw Error("unexpected changed path; inspect worktree");
  }
  console.log(JSON.stringify({engine_tree:target,path:rel,mode,changed:mode==="--apply",instruction:"Build a separate candidate. Explicit LEILA_CARD_METER=1 enables full timing; explicit 0 suppresses it. Absent meter counters are not zero. Compare only with matched NOFG gameplay."},null,2))
 }catch(e){console.error(e.message);process.exitCode=1}
}
module.exports={patch};
