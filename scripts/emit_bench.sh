#!/bin/bash
# emit_bench.sh NAME [VAR=VALUE...]: translate the top shaders with the runtime environment plus overrides,
# compile with RGA, print the weighted summary. Uses the emit_one example from D:/Dev/leila-target-r6.
name=$1; shift
. /d/Dev/leila-out/emit_env.sh
for kv in "$@"; do export "$kv"; done
S=/d/Dev/leila-bench/shader-study
rm -rf $S/emit-$name
/d/Dev/leila-target-r6/release/examples/emit_one.exe "D:\Dev\leila-bench\shader-study\emit-$name" $S/top/*.cdxil 2>&1 | tail -1
python /d/Dev/leila-out/shader_census.py 'D:\Dev\leila-bench\runs\r46-meter\stderr.log' 'D:\Dev\leila-bench\shaders-r6' "D:\Dev\leila-bench\shader-study\census-$name.csv" 30 "D:\Dev\leila-bench\shader-study\emit-$name" | tail -1
