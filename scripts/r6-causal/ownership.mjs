function need(ok,msg){if(!ok)throw Error(msg)}

function residencyRequirement({globalTicket,resources,complete}) {
  need(Number.isSafeInteger(globalTicket)&&globalTicket>=0,"global ticket");
  if(!complete||!Array.isArray(resources))return {ticket:globalTicket,qualified:false,reason:"incomplete resource closure"};
  let ticket=0;
  const ids=new Set();
  for(const r of resources){
    if(!r||typeof r.id!=="string"||!r.id||!Number.isSafeInteger(r.generation)||r.generation<0||
       typeof r.fenceEpoch!=="string"||!r.fenceEpoch||r.leaseRetained!==true||
       !Number.isSafeInteger(r.ticket)||r.ticket<0||r.ticket>globalTicket||
       r.ticketEpoch!==r.fenceEpoch||r.generation!==r.ticketGeneration||
       r.generation!==r.currentGeneration||ids.has(r.id)){
      return {ticket:globalTicket,qualified:false,reason:"unqualified resource generation/lease"};
    }
    ids.add(r.id);
    ticket=Math.max(ticket,r.ticket);
  }
  // This model assumes all validated tickets belong to one current monotonic
  // residency timeline. Mixing epochs is not a numerical max operation.
  if(new Set(resources.map(r=>r.fenceEpoch)).size>1)
    return {ticket:globalTicket,qualified:false,reason:"mixed fence epochs"};
  return {ticket,qualified:true,reason:"complete retained resource closure"};
}

function waitDecision({required,completed,enqueued,sameTimeline,deviceLost=false}){
  need(Number.isSafeInteger(required)&&required>=0,"required ticket");
  need(Number.isSafeInteger(completed)&&completed>=0,"completed ticket");
  need(Number.isSafeInteger(enqueued)&&enqueued>=0,"enqueued ticket");
  if(deviceLost)return "fail-device-lost";
  if(required<=completed)return "already-completed";
  if(sameTimeline&&required<=enqueued)return "already-ordered-on-this-queue";
  return "enqueue-wait";
}

function commitWait(previous,required,success,sameTimeline){
  need(Number.isSafeInteger(previous)&&previous>=0&&Number.isSafeInteger(required)&&required>=0,"wait watermark");
  // Call this only after the corresponding native Wait has succeeded and
  // under the same queue-ordering/retained-identity admission lock.
  if(!success)return previous;
  return sameTimeline?Math.max(previous,required):required;
}

function retirement({nativeComplete,deviceLost=false,resourceLeasesRetained,ownedLandingPacket,guestPublished,needsLanding}){
  if(deviceLost)return {retireNative:false,publishGuest:false,recycleGuestOwners:false,fail:true};
  const safeNative=nativeComplete&&resourceLeasesRetained&&(!needsLanding||ownedLandingPacket);
  return {retireNative:safeNative,publishGuest:!!(nativeComplete&&(!needsLanding||guestPublished)),
    recycleGuestOwners:!!(nativeComplete&&(!needsLanding||guestPublished)),fail:false};
}

function test(){
 const good={id:"a",generation:7,currentGeneration:7,ticketGeneration:7,fenceEpoch:"residency-1",ticketEpoch:"residency-1",ticket:4,leaseRetained:true};
 const cases=[];
 function eq(a,b,n){need(JSON.stringify(a)===JSON.stringify(b),n);cases.push(n);}
 eq(residencyRequirement({globalTicket:99,resources:[good],complete:true}).ticket,4,"unrelated global residency request is not a dependency");
 eq(residencyRequirement({globalTicket:99,resources:[good,{...good,id:"b",ticket:7}],complete:true}).ticket,7,"qualified closure max");
 eq(residencyRequirement({globalTicket:99,resources:[good],complete:false}).ticket,99,"unknown closure preserves global wait");
 eq(residencyRequirement({globalTicket:99,resources:[{...good,currentGeneration:8}],complete:true}).qualified,false,"reused allocation rejected");
 eq(residencyRequirement({globalTicket:99,resources:[{...good,leaseRetained:false}],complete:true}).qualified,false,"missing lease rejected");
 eq(residencyRequirement({globalTicket:99,resources:[good,{...good,id:"b",fenceEpoch:"new",ticketEpoch:"new"}],complete:true}).qualified,false,"epoch mixing rejected");
 eq(waitDecision({required:4,completed:2,enqueued:5,sameTimeline:true}),"already-ordered-on-this-queue","ordered wait deduplication");
 eq(waitDecision({required:4,completed:2,enqueued:5,sameTimeline:false}),"enqueue-wait","another queue/fence epoch cannot inherit watermark");
 eq(waitDecision({required:4,completed:5,enqueued:0,sameTimeline:false}),"already-completed","actual completion");
 eq(waitDecision({required:4,completed:5,enqueued:5,sameTimeline:true,deviceLost:true}),"fail-device-lost","device loss dominates");
 eq(commitWait(3,5,false,true),3,"failure never publishes wait");
 eq(commitWait(3,5,true,true),5,"successful wait watermark");
 eq(retirement({nativeComplete:true,resourceLeasesRetained:true,ownedLandingPacket:true,needsLanding:true,guestPublished:false}),{retireNative:true,publishGuest:false,recycleGuestOwners:false,fail:false},"split GPU lifetime from guest publication");
 eq(retirement({nativeComplete:true,resourceLeasesRetained:true,ownedLandingPacket:false,needsLanding:true,guestPublished:false}).retireNative,false,"no split without owned landing work");
 eq(retirement({nativeComplete:true,resourceLeasesRetained:false,ownedLandingPacket:true,needsLanding:true,guestPublished:true}).retireNative,false,"no premature native retirement");
 eq(retirement({nativeComplete:true,resourceLeasesRetained:true,ownedLandingPacket:true,needsLanding:true,guestPublished:true}).publishGuest,true,"publication after landing");
 eq(retirement({nativeComplete:false,resourceLeasesRetained:true,ownedLandingPacket:true,needsLanding:false,guestPublished:false}).publishGuest,false,"not before native completion");
 eq(retirement({nativeComplete:true,resourceLeasesRetained:true,ownedLandingPacket:true,needsLanding:false,guestPublished:false,deviceLost:true}).fail,true,"device loss never becomes completion");
 return cases;
}
export {residencyRequirement,waitDecision,commitWait,retirement,test};
