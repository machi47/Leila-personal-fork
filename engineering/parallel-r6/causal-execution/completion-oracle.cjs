"use strict";
// Executable reference contract, not a live runtime scheduler.
function need(x,s){if(!x)throw Error(s)}

function u64(x){need(typeof x==="string"&&/^(0|[1-9]\d*)$/.test(x),"tokens must be decimal strings");const n=BigInt(x);need(n<=18446744073709551615n,"u64 overflow");return n}

function natural(x,s){need(Number.isSafeInteger(x)&&x>=0,`invalid ${s}`);return x}

class CompletionLedger{
 constructor({epoch,list_cap,landing_cap,queues}){
  need(typeof epoch==="string"&&epoch,"missing epoch");
  this.epoch=epoch;this.listCap=natural(list_cap,"list cap");this.landingCap=natural(landing_cap,"landing cap");
  need(this.listCap>0&&Array.isArray(queues)&&queues.length>0,"invalid queue configuration");
  this.queues=new Map();for(const q of queues){need(typeof q==="string"&&q&&!this.queues.has(q),"invalid/duplicate queue");this.queues.set(q,{submitted:0n,completed:0n})}
  this.flights=new Map();this.guests=new Map();this.listUsed=0;this.landingUsed=0;this.lost=false;
 }
 alive(epoch){need(!this.lost,"device epoch quarantined");need(epoch===this.epoch,"wrong device epoch")}
 queue(name){const q=this.queues.get(name);need(q,"unknown queue");return q}
 flight(id){const f=this.flights.get(id);need(f,"unknown flight");return f}
 guest(id,generation){const g=this.guests.get(id);need(g&&g.generation===generation,"unknown or stale guest fence");return g}
 admit(x){
  this.alive(x.epoch);const q=this.queue(x.queue),token=u64(x.token);
  need(typeof x.id==="string"&&x.id&&!this.flights.has(x.id),"duplicate flight");
  need(token>q.submitted&&token<18446744073709551615n,"nonmonotonic/removed-device token");
  const lists=natural(x.lists,"lists"),bytes=natural(x.landing_bytes,"landing bytes");
  need(lists>0,"empty flight");need(typeof x.mapping_generation==="string"&&x.mapping_generation,"missing generation");
  if(lists>this.listCap-this.listUsed||bytes>this.landingCap-this.landingUsed)return false;
  // A declaration of a detached packet is an input contract; verify it at each actual source adapter.
  const owns=x.landing_packet_owns_all_references===true;
  this.flights.set(x.id,{id:x.id,queue:x.queue,token,lists,bytes,owns,generation:x.mapping_generation,gpuDone:false,published:false,listReleased:false});
  q.submitted=token;this.listUsed+=lists;this.landingUsed+=bytes;return true;
 }
 releaseLists(f){if(!f.listReleased){need(f.gpuDone&&(f.owns||f.published),"premature list reuse");this.listUsed-=f.lists;f.listReleased=true}}
 complete({epoch,queue,value}){
  this.alive(epoch);const q=this.queue(queue),v=u64(value);
  if(v===18446744073709551615n){this.lost=true;return {lost:true,released:[]}}
  need(v>=q.completed&&v<=q.submitted,"unknown or regressing completion");
  q.completed=v;const released=[];
  for(const f of this.flights.values())if(f.queue===queue&&f.token<=v&&!f.gpuDone){f.gpuDone=true;if(f.owns){this.releaseLists(f);released.push(f.id)}}
  return {lost:false,released};
 }
 publish({epoch,id,mapping_generation,publication_proven}){
  this.alive(epoch);const f=this.flight(id);
  need(f.gpuDone&&!f.published,"publication before GPU completion or repeated publication");
  need(f.generation===mapping_generation&&publication_proven===true,"stale or unproved CPU publication");
  f.published=true;this.landingUsed-=f.bytes;this.releaseLists(f);
 }
 createGuest({epoch,id,generation,initial,exclusive_queue,lifetime_exclusive_signal_proven}){
  this.alive(epoch);need(typeof id==="string"&&id&&!this.guests.has(id),"duplicate guest id");
  need(typeof generation==="string"&&generation,"missing guest generation");this.queue(exclusive_queue);
  this.guests.set(id,{generation,value:u64(initial),exclusive_queue,eligible:lifetime_exclusive_signal_proven===true,addressExposed:false,pending:[],lastQueued:u64(initial)});
 }
 exposeAddress({epoch,id,generation}){this.alive(epoch);const g=this.guest(id,generation);g.addressExposed=true;g.eligible=false}
 cpuSignal({epoch,id,generation,value}){this.alive(epoch);const g=this.guest(id,generation);g.value=u64(value);g.eligible=false}
 queuedSignal({epoch,id,generation,value,flight,covered_flights,signal_order_proven}){
  this.alive(epoch);const g=this.guest(id,generation),f=this.flight(flight),v=u64(value);
  const covered=Array.isArray(covered_flights)?covered_flights:[];
  const coverage=covered.includes(flight)&&covered.every(x=>this.flights.has(x)&&this.flight(x).queue===f.queue&&this.flight(x).token<=f.token)&&[...this.flights.values()].filter(p=>p.queue===f.queue&&p.token<=f.token&&!p.published).every(p=>covered.includes(p.id));
  // No speculative token or same-pointer reuse. A native ticket only follows real accepted submission.
  if(!g.eligible||g.addressExposed||f.queue!==g.exclusive_queue||v<=g.lastQueued||!coverage||signal_order_proven!==true){g.eligible=false;return false}
  g.pending.push({value:v,queue:f.queue,token:f.token,flight,covered:[...new Set(covered)]});g.lastQueued=v;return true;
 }
 gpuWait({epoch,id,generation,value,consumer_queue,proof}){
  this.alive(epoch);const g=this.guest(id,generation),want=u64(value);this.queue(consumer_queue);
  if(g.value>=want)return {decision:"guest_published"};
  const required=["complete_footprint","cpu_preparation_independent","physical_generation_proven","descriptor_lifetime_owned","native_states_proven","alias_order_proven","no_observable_intermediate_boundary"];
  if(!g.eligible||g.addressExposed||!required.every(k=>proof?.[k]===true))return {decision:"legacy_wait"};
  const ticket=g.pending.find(t=>t.value>=want);
  if(!ticket)return {decision:"legacy_wait"};
  // Ticket exists only for an already submitted producer prefix; CPU fence state is unchanged.
  return {decision:ticket.queue===consumer_queue?"same_native_queue_order":"native_queue_wait",producer_queue:ticket.queue,producer_token:ticket.token.toString(),guest_value:g.value.toString(),covered_flights:ticket.covered.slice()};
 }
 publishGuest({epoch,id,generation,value}){
  this.alive(epoch);const g=this.guest(id,generation),v=u64(value);
  if(!g.eligible||g.addressExposed)return {decision:"legacy_publication_required"};
  const t=g.pending[0];need(t&&t.value===v,"guest signals must publish in original order");
  need(t.covered.every(x=>this.flight(x).published),"CPU visibility not yet established");
  g.value=v;g.pending.shift();return {decision:"published"};
 }
 snapshot(){return {epoch:this.epoch,lost:this.lost,list_used:this.listUsed,landing_used:this.landingUsed,flights:[...this.flights.values()].map(f=>({...f,token:f.token.toString()})),guests:[...this.guests.entries()].map(([id,g])=>({id,generation:g.generation,value:g.value.toString(),eligible:g.eligible,pending:g.pending.map(t=>({...t,token:t.token.toString(),value:t.value.toString()}))}))}}
}

function completionTests(){
 let n=0;const eq=(a,b,s)=>{need(JSON.stringify(a)===JSON.stringify(b),s);n++};const throws=(f,s)=>{let yes=false;try{f()}catch{yes=true}need(yes,s);n++};
 const ep="d1",cfg={epoch:ep,list_cap:4,landing_cap:100,queues:["direct","compute","copy"]};
 const x=(id,queue,token,owns=true,bytes=40)=>({epoch:ep,id,queue,token,lists:2,landing_bytes:bytes,mapping_generation:"m1",landing_packet_owns_all_references:owns});
 const full={complete_footprint:true,cpu_preparation_independent:true,physical_generation_proven:true,descriptor_lifetime_owned:true,native_states_proven:true,alias_order_proven:true,no_observable_intermediate_boundary:true};
 const g=(o={})=>({epoch:ep,id:"f",generation:"g1",...o});
 const a=new CompletionLedger(cfg);
 eq(a.admit(x("A","direct","1")),true,"admit A");eq(a.admit(x("B","copy","1",false)),true,"admit B");
 eq(a.admit(x("C","direct","2")),false,"bounded list credit");
 throws(()=>a.publish({epoch:ep,id:"A",mapping_generation:"m1",publication_proven:true}),"publish before completion");
 eq(a.complete({epoch:ep,queue:"direct",value:"1"}),{lost:false,released:["A"]},"GPU complete frees owned list only");
 eq(a.snapshot().landing_used,80,"landing credit held");
 eq(a.admit(x("C","direct","2")),false,"landing cap independent");
 eq(a.complete({epoch:ep,queue:"copy",value:"1"}).released,[],"undetched packet retains list");
 eq(a.snapshot().list_used,2,"B list held");
 throws(()=>a.publish({epoch:ep,id:"A",mapping_generation:"m2",publication_proven:true}),"generation mismatch");
 a.publish({epoch:ep,id:"A",mapping_generation:"m1",publication_proven:true});
 eq(a.admit(x("C","direct","2")),true,"reuse after credit available");
 a.publish({epoch:ep,id:"B",mapping_generation:"m1",publication_proven:true});
 eq(a.snapshot().list_used,2,"B list returned after publish");
 throws(()=>a.publish({epoch:ep,id:"A",mapping_generation:"m1",publication_proven:true}),"double publication");
 throws(()=>a.complete({epoch:"old",queue:"direct",value:"2"}),"stale device epoch");
 throws(()=>a.complete({epoch:ep,queue:"direct",value:"3"}),"unsubmitted completion");
 a.createGuest(g({initial:"0",exclusive_queue:"direct",lifetime_exclusive_signal_proven:true}));
 eq(a.queuedSignal(g({value:"10",flight:"C",covered_flights:["A","C"],signal_order_proven:true})),true,"ticket");
 eq(a.gpuWait(g({value:"10",consumer_queue:"compute",proof:full})).decision,"native_queue_wait","GPU-only dependency");
 eq(a.gpuWait(g({value:"10",consumer_queue:"direct",proof:full})).decision,"same_native_queue_order","direct order");
 eq(a.snapshot().guests[0].value,"0","no early CPU signal");
 eq(a.gpuWait(g({value:"10",consumer_queue:"compute",proof:{...full,cpu_preparation_independent:false}})).decision,"legacy_wait","CPU consumer waits");
 eq(a.gpuWait(g({value:"11",consumer_queue:"compute",proof:full})).decision,"legacy_wait","missing signal");
 throws(()=>a.publishGuest(g({value:"10"})),"guest CPU fence cannot publish before landing");
 a.complete({epoch:ep,queue:"direct",value:"2"});
 throws(()=>a.publishGuest(g({value:"10"})),"completion is not CPU visibility");
 a.publish({epoch:ep,id:"C",mapping_generation:"m1",publication_proven:true});
 eq(a.publishGuest(g({value:"10"})),{decision:"published"},"publish original guest value");
 eq(a.gpuWait(g({value:"9",consumer_queue:"compute",proof:full})).decision,"guest_published","already reached");
 a.exposeAddress(g());eq(a.gpuWait(g({value:"11",consumer_queue:"compute",proof:full})).decision,"legacy_wait","raw fence address invalidates");
 a.cpuSignal(g({value:"1"}));eq(a.snapshot().guests[0].value,"1","guest rewind retained");
 eq(a.queuedSignal(g({value:"12",flight:"C",covered_flights:["C"],signal_order_proven:true})),false,"no fast path after external signal");
 throws(()=>a.gpuWait(g({generation:"g2",value:"1",consumer_queue:"copy",proof:full})),"stale guest generation");
 const uncertified=new CompletionLedger(cfg);uncertified.admit(x("A","direct","1"));
 uncertified.createGuest(g({initial:"0",exclusive_queue:"direct"}));
 eq(uncertified.queuedSignal(g({value:"2",flight:"A",covered_flights:["A"],signal_order_proven:true})),false,"absence of past CPU signals is not a lifetime proof");
 const prefix=new CompletionLedger(cfg);prefix.admit(x("A","direct","1"));prefix.admit(x("B","direct","2"));
 prefix.createGuest(g({initial:"0",exclusive_queue:"direct",lifetime_exclusive_signal_proven:true}));
 eq(prefix.queuedSignal(g({value:"2",flight:"B",covered_flights:["B"],signal_order_proven:true})),false,"omitted unpublished producer prefix");
 const b=new CompletionLedger(cfg);b.admit(x("A","direct","1"));
 b.createGuest(g({initial:"0",exclusive_queue:"direct",lifetime_exclusive_signal_proven:true}));
 eq(b.queuedSignal(g({value:"2",flight:"A",covered_flights:["A"],signal_order_proven:true})),true,"monotonic signal");
 eq(b.queuedSignal(g({value:"1",flight:"A",covered_flights:["A"],signal_order_proven:true})),false,"rewind disqualifies");
 eq(b.gpuWait(g({value:"2",consumer_queue:"compute",proof:full})).decision,"legacy_wait","stale ticket cannot route");
 eq(b.complete({epoch:ep,queue:"direct",value:"18446744073709551615"}),{lost:true,released:[]},"device removed is not completed");
 eq(b.snapshot().list_used,2,"loss quarantines credits");
 throws(()=>b.publish({epoch:ep,id:"A",mapping_generation:"m1",publication_proven:true}),"loss rejects publication");
 throws(()=>u64(1),"numeric fence tokens rejected");
 return {passed:n};
}
if(require.main===module){try{console.log(JSON.stringify(completionTests(),null,2))}catch(e){console.error(e.message);process.exitCode=1}}
module.exports={CompletionLedger,completionTests};
