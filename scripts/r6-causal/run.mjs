#!/usr/bin/env node
import {readFileSync,writeFileSync} from "node:fs";
import {timelineReport,graphReport,boundaryPlan,selfTest} from "./core.mjs";
try {
  const [command,file,...args]=process.argv.slice(2);
  if(command==="selftest"){console.log(JSON.stringify({passed:selfTest()},null,2));}
  else {
    if(!file||!["timeline","graph","boundaries"].includes(command))throw Error("usage: node run.mjs selftest | timeline TRACE.json [--lost N] | graph GRAPH.json [--scale KIND=FRACTION ...] | boundaries JOBS.json [--out FILE]");
    let lost, output;const factors=Object.create(null);
    for(let i=0;i<args.length;i++){
      const a=args[i],v=args[++i];
      if(v===undefined)throw Error("Missing option value: "+a);
      if(a==="--out")output=v;
      else if(a==="--lost"&&command==="timeline")lost=Number(v);
      else if(a==="--scale"&&command==="graph"){const p=v.indexOf("=");if(p<1||p===v.length-1)throw Error("Expected KIND=FRACTION");factors[v.slice(0,p)]=Number(v.slice(p+1));}
      else throw Error("Unknown option: "+a);
    }
    const input=JSON.parse(readFileSync(file,"utf8").replace(/^\uFEFF/,""));
    const report=command==="timeline"?timelineReport(input,{reportedLost:lost}):command==="graph"?graphReport(input,factors):boundaryPlan(input);
    const result=JSON.stringify(report,null,2)+"\n";
    if(output)writeFileSync(output,result,{flag:"wx"});else process.stdout.write(result);
  }
} catch(e){console.error("r6-causal:",e.message);process.exitCode=1;}
