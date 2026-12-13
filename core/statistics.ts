type Frame = {scope:string,id:number,card:number,actor:number};
export type CardTotal = [side:number,key:string,aura:number,life:number,uses:number,covers:number];
const basicTypes=['advance','retreat','recover','focus'] as const;
export type BasicCounts=Record<typeof basicTypes[number],number>;
export type CardEvent = {first:number,last:number,kind:'use'|'cover'|'damage',side:number|null,
  target:number|null,instance:number,key:string|null,aura:number,life:number};
export function statistics(raw:any, initial:any[], numeric:Record<string,string>) {
  const local=raw.LocalPlayerId;
  const names={...raw.InitData?.AllCardsData};
  const owners=new Map(initial.map(c=>[c.ID,c.OwnerId]));
  const zones=(items:any[]=[])=>new Map<number,any>((items??[]).map(z=>[z.ID,z]));
  const cardZones=zones(raw.InitData?.CardZones),tokenZones=zones(raw.InitData?.TokenZones);
  const actions=(raw.Records??[]).filter((r:any)=>r.Action).map((r:any)=>({...r.Action,index:r.Index??0}));
  const basics=new Set(actions.filter((a:any)=>a.ActionType===5 && a.Group).map((a:any)=>a.Group));
  const counts:BasicCounts[]=[0,1].map(()=>({advance:0,retreat:0,recover:0,focus:0}));
  // The basic action marker often has PlayerId -1. Its token move can precede it.
  const movers=new Map<number,number>();
  for(const a of actions){
    const p=a.Payload?.[1];
    if(a.ActionType!==2 || a.ActionReason!==2 || !basics.has(a.Group) || !(p?.MoveCount>0))continue;
    const player=[a.PlayerId,tokenZones.get(p.OriginZoneId)?.PlayerId,tokenZones.get(p.TargetZoneId)?.PlayerId].find(id=>id>0);
    if(player)movers.set(a.Group,player);
  }
  const stack:Frame[]=[];
  const events:CardEvent[]=[];
  let marker:{group:number,reason:number,target:number,card:number}|undefined;
  let segment:{actor:number,card:number,target:number,aura:number,life:number,first:number,last:number}|undefined;
  const side=(player:number)=>player>0 && local>0?Number(player!==local):null;
  function flush() {
    if(segment && (segment.aura>0 || segment.life>0)) {
      events.push({first:segment.first,last:segment.last,kind:'damage',side:side(segment.actor),target:side(segment.target),
        instance:segment.card,key:names[segment.card]??null,aura:Math.max(0,segment.aura),life:Math.max(0,segment.life)});
    }
    segment=undefined;
  }
  function close(index:number) {
    if(index<0 || index>=stack.length) return;
    const card=stack.at(-1)?.card;
    stack.splice(index);
    if(card!==stack.at(-1)?.card) flush();
  }
  function push(scope:string,id:number,card:number,actor:number) {
    if(stack.at(-1)?.card!==card || scope==="play") flush();
    stack.push({scope,id,card,actor});
  }
  for(const a of actions) {
    const p=a.Payload?.[1]??{}, type=a.ActionType, g=a.Group;
    const card=p.CardId??0, owner=p.UserId || p.OwnerId || p.PlayerId || owners.get(card) || 0;
    const top=stack.at(-1);
    if(type!==2 && type!==301) marker=undefined;
    switch(type) {
      case 5:{
        const kind=basicTypes[p.Type-1];
        const player=side(a.PlayerId>0?a.PlayerId:movers.get(g)??0);
        if(kind && player!==null)counts[player][kind]++;
        break;
      }
      case 205:
        push("pending",card,card,p.UserId);
        if(p.UserId>0) owners.set(card,p.UserId);
        if([0,4117].includes(raw.MatchSetting?.Version)) names[card]??=numeric[p.CardDataId];
        break;
      case 206:{
        close(stack.findLastIndex(f=>f.scope==="pending" && f.id===card));
        if(owner>0) owners.set(card,owner);
        push("play",card,card,owner);
        events.push({first:a.index,last:a.index,kind:'use',side:side(owner),target:null,instance:card,key:names[card]??null,aura:0,life:0});
        break;
      }
      case 200:case 201:{
        const index=stack.findLastIndex(f=>f.scope==="attack" && f.id===p.AttackId);
        if(index>=0) close(index+1);
        else push("attack",p.AttackId,p.SourceCardId,p.OwnerId||owners.get(p.SourceCardId)||0);
        break;
      }
      case 202:close(stack.findLastIndex(f=>f.scope==="attack" && f.id===p.AttackId));break;
      case 304:if(top?.scope!=="effect" || top.card!==card) push("effect",card,card,owner);break;
      case 204:close(stack.findLastIndex(f=>f.scope==="effect" && f.id===p.EffectId));break;
      case 301:
        marker={group:g,reason:p.DamageReason,target:a.PlayerId,card:p.DamageSource || (p.DamageReason===10000 && top?.scope==="attack"?top.card:0)};
        break;
      case 2:{
        if(p.MoveCount<=0 || p.TokenType!==1) break;
        const explicit=marker && marker.group===g && marker.reason===a.ActionReason;
        if(!explicit && (!top || top.scope==="pending" || (basics.has(g)&&a.ActionReason===2)))break;
        const source=explicit?marker!.card:top!.card;
        const actor=top?.card===source?top!.actor:owners.get(source)||0;
        const target=explicit?marker!.target:actor===local?(local===1?2:1):local;
        if(!target || target===actor || (!explicit && !actor))break;
        const from=tokenZones.get(p.OriginZoneId), to=tokenZones.get(p.TargetZoneId);
        const change=(kind:number)=>p.MoveCount*(Number(from?.PlayerId===target && from?.Type===kind)-Number(to?.PlayerId===target && to?.Type===kind));
        const aura=change(514),life=change(513);
        if(!aura && !life)break;
        if(!segment || segment.actor!==actor || segment.target!==target || segment.card!==source){
          flush();segment={actor,target,card:source,aura:0,life:0,first:a.index,last:a.index};
        }
        segment.last=a.index;segment.aura+=aura;segment.life+=life;
        break;
      }
      case 1:{
        const from=cardZones.get(p.OriginZoneId),to=cardZones.get(p.TargetZoneId);
        for(const id of p.CardIds??[]){
          if(a.ActionReason===3 && basics.has(g) && from?.Type===258 && to?.Type===259 && from.PlayerId===to.PlayerId){
            events.push({first:a.index,last:a.index,kind:'cover',side:side(from.PlayerId),target:null,instance:id,key:names[id]??null,aura:0,life:0});
          }
          if(from?.Type===263 && to?.Type!==263) close(stack.findLastIndex(f=>["play","pending"].includes(f.scope)&&f.card===id));
        }
        break;
      }
      case 11:case 306:flush();stack.length=0;break;
    }
  }
  flush();
  events.sort((a,b)=>a.first-b.first);
  const totals=summarize(events,true);
  return {events,cards:totals.filter(c=>c[1]),unidentified:totals.filter(c=>!c[1]),counts};
}

export function summarize(events:CardEvent[],includeUnidentified=false):CardTotal[] {
  const totals=new Map<string,CardTotal>();
  for(const e of events){
    if(e.side===null||(!includeUnidentified&&!e.key))continue;
    const key=e.key??'';
    const id=e.side+':'+key;
    const t:CardTotal=totals.get(id)??[e.side,key,0,0,0,0];
    t[2]+=e.aura;t[3]+=e.life;t[4]+=Number(e.kind==='use');t[5]+=Number(e.kind==='cover');
    totals.set(id,t);
  }
  return [...totals.values()].sort((a,b)=>a[0]-b[0] || (a[1]<b[1]?-1:a[1]>b[1]?1:0));
}
