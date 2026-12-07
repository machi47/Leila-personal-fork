function cls(h){return (h&0x7c00)===0x7c00?((h&1023)?((h&512)?"qnan":"snan"):"inf"):(h&0x7fff)===0?"zero":(h&0x7c00)===0?"sub":"normal"}

function units(h){let e=(h>>10)&31,f=h&1023;if(e===31)throw Error("nonfinite");let v=e?BigInt(1024+f)<<BigInt(e-1):BigInt(f);return h&32768?-v:v}

function numberOf(h){let e=(h>>10)&31,f=h&1023,s=h&32768?-1:1;return e===31?(f?NaN:s*Infinity):e?s*(1024+f)*2**(e-25):s*f*2**-24}

function isNaN16(h){return (h&0x7fff)>0x7c00}

function same(a,b){return a===b||isNaN16(a)&&isNaN16(b)}

function assert(x,msg){if(!x)throw Error(msg)}

function quant(x,mode=0,negativeZero=false,overflowClamp=false){let neg=x<0n||x===0n&&negativeZero,s=neg?32768:0,n=x<0n?-x:x;if(n===0n)return s;let shift=Math.max(24,n.toString(2).length-11),d=1n<<BigInt(shift),q=n/d,r=n%d;let up=mode===0?(2n*r>d||2n*r===d&&(q&1n)!==0n):mode===1?!neg&&r!==0n:mode===2?neg&&r!==0n:false;if(up)q++;if(q>=2048n){q>>=1n;shift++}if(shift>53){return s|((overflowClamp||mode===3||mode===1&&neg||mode===2&&!neg)?0x7bff:0x7c00)}if(q===0n)return s;if(shift===24&&q<1024n)return s|Number(q);let e=shift-23;return s|(e<<10)|Number(q-1024n)}

function exact(op,a,b,c=0,mode=0,denorm=3,overflowClamp=false,clamp=false,dx10=true){let h=[a,b,c].map(v=>!(denorm&1)&&cls(v)==="sub"?v&32768:v);[a,b,c]=h;let ar=op==="fma"?h:h.slice(0,2);let special=ar.some(v=>isNaN16(v)||cls(v)==="inf");let result;if(special){let [x,y,z]=h.map(numberOf),v=op==="add"?x+y:op==="mul"?x*y:x*y+z;result=Number.isNaN(v)?0x7e00:v===Infinity?0x7c00:v===-Infinity?0xfc00:quant(BigInt(v*2**48),mode,Object.is(v,-0),overflowClamp)}else{let A=units(a),B=units(b),C=units(c),v=op==="add"?(A+B)<<24n:op==="mul"?A*B:A*B+(C<<24n);let pneg=((a^b)&32768)!==0;let negzero=op==="mul"?pneg:op==="add"?(A===0n&&B===0n&&(a&b&32768)!==0||mode===2&&!(A===0n&&B===0n&&!(a&32768)&&!(b&32768))):((A===0n||B===0n)&&C===0n&&pneg&&(c&32768)!==0||mode===2&&!((A===0n||B===0n)&&C===0n&&!pneg&&!(c&32768)));result=quant(v,mode,negzero,overflowClamp)}if(!(denorm&2)&&cls(result)==="sub")result&=32768;if(clamp){if(isNaN16(result))return dx10?0:result;if(result&32768)return 0;if(result>0x3c00)return 0x3c00}return result}

const table=Array.from({length:0x7c00},(_,h)=>numberOf(h));
function numericRound(v,mode=0){if(Number.isNaN(v))return 0x7e00;let neg=v<0||Object.is(v,-0),s=neg?32768:0,x=Math.abs(v);if(!Number.isFinite(x))return s|0x7c00;let l=0,r=table.length;while(l+1<r){let m=(l+r)>>1;if(table[m]<=x)l=m;else r=m}if(table[l]===x)return s|l;if(mode===3||mode===1&&neg||mode===2&&!neg)return s|l;if(mode===1||mode===2)return s|(l+1);let upper=r===table.length?65536:table[r];return s|((x-table[l]>upper-x||x-table[l]===upper-x&&(l&1))?l+1:l)}

function float32Bits(v){let d=new DataView(new ArrayBuffer(4));d.setFloat32(0,v,false);return d.getUint32(0,false)}

function halfToFloatBits(h){let s=(h&32768)*65536,e=h>>10&31,f=h&1023;if(e===31)return (s|0x7f800000|(f<<13))>>>0;if(e)return (s|((e+112)<<23)|(f<<13))>>>0;if(!f)return s>>>0;let k=31-Math.clz32(f);return (s|((k+103)<<23)|((f<<(23-k))&0x7fffff))>>>0}

function packed(op,a,b,selLo=0,selHi=3,negLo=0,negHi=0,mode=0,denorm=3,clamp=false){let out=0;for(let lane=0;lane<2;lane++){let sel=lane?selHi:selLo,neg=lane?negHi:negLo;let A=((a>>>((sel&1)*16))&65535)^((neg&1)*32768);let B=((b>>>(((sel>>1)&1)*16))&65535)^(((neg>>1)&1)*32768);out|=exact(op,A,B,0,mode,denorm,false,clamp)<<(lane*16)}return out>>>0}

function join(a,b){return a===null?b:b===null?a:a===b?a:"unknown"}

function run(){let counts={unary:0,unaryNaNClass:0,arithmetic:0,expandedRne:0,legacyRtzMismatch:0,packed:0,counterexamples:0,midpoints:0,cfg:0};let mismatches=[];for(let h=0;h<65536;h++){let v=numberOf(h),bits=halfToFloatBits(h);if(isNaN16(h)){assert(Number.isNaN(v)&&((bits&0x7f800000)===0x7f800000)&&(bits&0x7fffff)!==0,"NaN class");counts.unaryNaNClass++}else{assert(bits===float32Bits(v),"f32 conversion "+h);assert(numericRound(v)===h,"round trip "+h);if(cls(h)!=="inf")assert(quant(units(h)<<24n,0,h===32768)===h,"exact round trip "+h)}counts.unary++}
for(let h=0;h<0x7c00;h++){let next=h===0x7bff?65536:table[h+1],mid=(table[h]+next)/2;for(let sign of [1,-1]){let x=mid*sign;for(let mode=0;mode<4;mode++){assert(quant(BigInt(x*2**48),mode)===numericRound(x,mode),"midpoint "+h);counts.midpoints++}}}
let boundary=[0,32768,1,2,3,0x3ff,0x400,0x401,0x1000,0x1001,0x3555,0x3800,0x3bff,0x3c00,0x3c01,0x3c02,0x4000,0x6400,0x6a01,0x7bfe,0x7bff,0x7c00,0x7c01,0x7e00,0x7fff];boundary=[...new Set(boundary.flatMap(h=>[h,h^32768]))];let seed=0x9367abcd;function rng(){seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;return seed>>>0}
function pair(a,b){for(let op of ["add","mul"]){let x=numberOf(a),y=numberOf(b),v=op==="add"?x+y:x*y;for(let mode=0;mode<4;mode++){let q=exact(op,a,b,0,mode);let ref=numericRound(v,mode);if(mode===2&&v===0&&op==="add"&&!(a===0&&b===0))ref=32768;assert(same(q,ref),`arithmetic ${op} ${a} ${b} ${mode}: ${q} != ${ref}`);counts.arithmetic++}let q=exact(op,a,b),f=Math.fround(v),ref=numericRound(f);assert(same(q,ref),"expanded RNE "+op+" "+a+" "+b);counts.expandedRne++;let rtz=numericRound(f,3);if(!same(q,rtz)){counts.legacyRtzMismatch++;if(mismatches.length<16)mismatches.push({op,a,b,rne:q,rtz})}}}
for(let a of boundary)for(let b of boundary)pair(a,b);for(let i=0;i<32768;i++)pair(rng()&65535,rng()&65535);
let examples=[{id:"odd-tie",op:"add",a:0x3c01,b:0x1000,rne:0x3c02,rtz:0x3c01},{id:"underflow-tie",op:"mul",a:1,b:0x3800,rne:0,rtz:0},{id:"subnormal",op:"mul",a:0x400,b:0x3800,rne:0x200,rtz:0x200},{id:"overflow",op:"mul",a:0x7bff,b:0x4000,rne:0x7c00,rtz:0x7bff},{id:"negative-zero",op:"mul",a:0x8000,b:0x3c00,rne:0x8000,rtz:0x8000}];for(let t of examples){assert(exact(t.op,t.a,t.b)===t.rne&&exact(t.op,t.a,t.b,0,3)===t.rtz,t.id);counts.counterexamples++}
let a=0x3c01,b=0x3bff,c=0xbc00;let fused=exact("fma",a,b,c),unfused=exact("add",exact("mul",a,b),c);assert(fused!==unfused,"contraction witness");counts.counterexamples++;examples.push({id:"fused-vs-unfused",a,b,c,fused,unfused});assert(exact("mul",0x400,0x3800,0,0,1)===0,"FTZ output");assert(exact("add",1,1,0,0,2)===0,"FTZ input");assert(exact("mul",0x7bff,0x4000,0,0,3,true)===0x7bff,"overflow clamp");counts.counterexamples+=3;examples.push({id:"output-ftz",a:0x400,b:0x3800,preserve:0x200,flush:0},{id:"input-ftz",a:1,b:1,preserve:2,flush:0},{id:"overflow-mode",a:0x7bff,b:0x4000,preserve:0x7c00,clamped:0x7bff});
let packedRows=[];for(let op of ["add","mul"])for(let lo=0;lo<4;lo++)for(let hi=0;hi<4;hi++)for(let nl=0;nl<4;nl++)for(let nh=0;nh<4;nh++)for(let clamp of [false,true]){let a=0xbc003c01,b=0x40001000;let q=packed(op,a,b,lo,hi,nl,nh,0,3,clamp);let ref=0;for(let lane=0;lane<2;lane++){let sel=lane?hi:lo,neg=lane?nh:nl;let aa=numberOf((a>>>((sel&1)*16))&65535),bb=numberOf((b>>>((sel>>1)*16))&65535);if(neg&1)aa=-aa;if(neg&2)bb=-bb;let v=op==="add"?aa+bb:aa*bb;if(clamp)v=Math.min(1,Math.max(0,v));ref|=numericRound(v)<<(16*lane)}assert(q===(ref>>>0),"packed");counts.packed++;if(!clamp&&nl===0&&nh===0)packedRows.push({op,a:a>>>0,b:b>>>0,selLo:lo,selHi:hi,negLo:nl,negHi:nh,expected:q})}
let cfg=[{left:0,right:3,expected:"unknown"},{left:0,right:0,expected:0},{left:"default",right:0,expected:"unknown"},{left:null,right:0,expected:0},{left:"unknown",right:0,expected:"unknown"}];for(let x of cfg){assert(join(x.left,x.right)===x.expected,"cfg");counts.cfg++}return {counts,seed:"0x9367abcd",boundaryCount:boundary.length,randomPairs:32768,examples,packedRows,cfg,firstLegacyRtzMismatches:mismatches,comparison:"exact bits except arithmetic NaN class; raw NaN payload and signed NaN not proven; directed zero follows IEEE",status:"pass"}}


function ternaryTests(){
  let check=0, mismatches=0, first=[];
  const boundary=[0,0x8000,1,0x8001,0x3ff,0x400,0x1000,0x3800,0x3bff,0x3c00,0x3c01,0x3e00,0xbc00,0x7bff,0x7c00,0x7e00,0x7c01];
  // Independent reference: all finite products of two half values are exact in binary64.
  // Sum can need >53 significant bits; double rounding may occur at a half midpoint.
  // For such cases use exact residual against the two neighboring half values.
  function ref(a,b,c){
    let x=numberOf(a),y=numberOf(b),z=numberOf(c),p=x*y,v=p+z;
    if(!Number.isFinite(v))return numericRound(v);
    // TwoSum: v+err is the exact sum of the binary64 product and addend.
    let zz=v-p, err=(p-(v-zz))+(z-zz);
    if(err===0)return numericRound(v);
    let sign=v<0?-1:1, mag=Math.abs(v), lo=0, hi=table.length;
    while(lo+1<hi){let m=(lo+hi)>>1;if(table[m]<=mag)lo=m;else hi=m}
    let up=hi===table.length?65536:table[hi],mid=(table[lo]+up)/2;
    if(mag===mid)return (sign<0?32768:0)|(err*sign>0?hi:lo);
    return numericRound(v);
  }
  function test(a,b,c){
    let q=exact("fma",a,b,c),r=ref(a,b,c);
    assert(same(q,r),"ternary "+[a,b,c,q,r]);
    check++;
    let w=numericRound(Math.fround(numberOf(a)*numberOf(b)+numberOf(c)));
    if(!same(q,w)){mismatches++;if(first.length<12)first.push({a,b,c,exact:q,f32ThenHalf:w})}
  }
  for(let a of boundary)for(let b of boundary)for(let c of boundary)test(a,b,c);
  let s=0x15ff52a9;function rng(){s^=s<<13;s^=s>>>17;s^=s<<5;return s&65535}
  for(let i=0;i<16384;i++)test(rng(),rng(),rng());
  // Exact product 1.50146484375 is midpoint; smallest negative half tips below midpoint
  // but a nearest-even f32 intermediate loses that perturbation.
  let a=0x3c01,b=0x3e00,c=0x8001;
  let q=exact("fma",a,b,c),w=numericRound(Math.fround(numberOf(a)*numberOf(b)+numberOf(c)));
  assert(q===0x3e01&&w===0x3e02,"f32 FMA double-rounding witness");test(a,b,c);
  return {check,mismatches,first,seed:"0x15ff52a9",doubleRounding:{a,b,c,exact:q,f32ThenHalf:w},status:"pass"};
}

console.log(JSON.stringify({...run(),ternary:ternaryTests()},null,2));
