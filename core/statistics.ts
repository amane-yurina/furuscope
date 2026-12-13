import {ActionType,GameReason,UIMarkType,CardZone,TokenZone,TokenType,supportsNumericCardIds} from './replay-codes.ts';
import {Side,SIDES,opponentOf} from './game-rules.ts';

type Frame = {scope:string,id:number,card:number,actor:number};
export type CardTotal = [side:Side,key:string,aura:number,life:number,uses:number,covers:number];
// MarkAnimation also includes unrelated UI marks. Only basic actions count.
export type BasicCounts=Record<'advance'|'retreat'|'recover'|'focus'|'breakaway',number>;
const basicActions:Partial<Record<number,keyof BasicCounts>> = {
  [UIMarkType.Forward]: 'advance',
  [UIMarkType.Back]: 'retreat',
  [UIMarkType.Aura]: 'recover',
  [UIMarkType.Flare]: 'focus',
  [UIMarkType.Breakaway]: 'breakaway',
};
export type CardEvent = {first:number,last:number,kind:'use'|'cover'|'damage',side:Side|null,
  target:Side|null,instance:number,key:string|null,aura:number,life:number};
export function statistics(raw:any, initial:any[], numeric:Record<string,string>) {
  const local=raw.LocalPlayerId;
  const names={...raw.InitData?.AllCardsData};
  const owners=new Map(initial.map(c=>[c.ID,c.OwnerId]));
  const zones=(items:any[]=[])=>new Map<number,any>((items??[]).map(z=>[z.ID,z]));
  const cardZones=zones(raw.InitData?.CardZones),tokenZones=zones(raw.InitData?.TokenZones);
  const actions=(raw.Records??[]).filter((r:any)=>r.Action).map((r:any)=>({...r.Action,index:r.Index??0}));
  const basics=new Set(actions.filter((a:any)=>a.ActionType===ActionType.MarkAnimation && a.Group).map((a:any)=>a.Group));
  const counts:BasicCounts[]=SIDES.map(()=>({advance:0,retreat:0,recover:0,focus:0,breakaway:0}));
  // The basic action marker often has PlayerId -1. Its token move can precede it.
  const movers=new Map<number,number>();
  for(const a of actions){
    const p=a.Payload?.[1];
    if(a.ActionType!==ActionType.MoveToken || a.ActionReason!==GameReason.BasicAction || !basics.has(a.Group) || !(p?.MoveCount>0))continue;
    const player=[a.PlayerId,tokenZones.get(p.OriginZoneId)?.PlayerId,tokenZones.get(p.TargetZoneId)?.PlayerId].find(id=>id>0);
    if(player)movers.set(a.Group,player);
  }
  const stack:Frame[]=[];
  const events:CardEvent[]=[];
  let marker:{group:number,reason:number,target:number,card:number}|undefined;
  let segment:{actor:number,card:number,target:number,aura:number,life:number,first:number,last:number}|undefined;
  const side=(player:number)=>player>0 && local>0?(player===local?Side.Local:Side.Opponent):null;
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
    if(type!==ActionType.MoveToken && type!==ActionType.RecordAssignDamage) marker=undefined;
    switch(type) {
      case ActionType.MarkAnimation:{
        const kind=basicActions[Number(p.Type)];
        const player=side(a.PlayerId>0?a.PlayerId:movers.get(g)??0);
        if(kind && player!==null)counts[player][kind]++;
        break;
      }
      case ActionType.DeclarePlayCard:
        push("pending",card,card,p.UserId);
        if(p.UserId>0) owners.set(card,p.UserId);
        if(supportsNumericCardIds(raw.MatchSetting?.Version)) names[card]??=numeric[p.CardDataId];
        break;
      case ActionType.UpdateUsingCard:{
        close(stack.findLastIndex(f=>f.scope==="pending" && f.id===card));
        if(owner>0) owners.set(card,owner);
        push("play",card,card,owner);
        events.push({first:a.index,last:a.index,kind:'use',side:side(owner),target:null,instance:card,key:names[card]??null,aura:0,life:0});
        break;
      }
      case ActionType.UpdateAttack:
      case ActionType.GenerateAttack:{
        const index=stack.findLastIndex(f=>f.scope==="attack" && f.id===p.AttackId);
        if(index>=0) close(index+1);
        else push("attack",p.AttackId,p.SourceCardId,p.OwnerId||owners.get(p.SourceCardId)||0);
        break;
      }
      case ActionType.GenerateAttackComplete:close(stack.findLastIndex(f=>f.scope==="attack" && f.id===p.AttackId));break;
      case ActionType.RecordCardEffect:if(top?.scope!=="effect" || top.card!==card) push("effect",card,card,owner);break;
      case ActionType.EffectComplete:close(stack.findLastIndex(f=>f.scope==="effect" && f.id===p.EffectId));break;
      case ActionType.RecordAssignDamage:
        marker={group:g,reason:p.DamageReason,target:a.PlayerId,card:p.DamageSource || (p.DamageReason===GameReason.AttackDamage && top?.scope==="attack"?top.card:0)};
        break;
      case ActionType.MoveToken:{
        if(p.MoveCount<=0 || p.TokenType!==TokenType.Normal) break;
        const explicit=marker && marker.group===g && marker.reason===a.ActionReason;
        if(!explicit && (!top || top.scope==="pending" || (basics.has(g)&&a.ActionReason===GameReason.BasicAction)))break;
        const source=explicit?marker!.card:top!.card;
        const actor=top?.card===source?top!.actor:owners.get(source)||0;
        const target=explicit?marker!.target:actor===local?opponentOf(local):local;
        if(!target || target===actor || (!explicit && !actor))break;
        const from=tokenZones.get(p.OriginZoneId), to=tokenZones.get(p.TargetZoneId);
        const change=(kind:TokenZone)=>p.MoveCount*(Number(from?.PlayerId===target && from?.Type===kind)-Number(to?.PlayerId===target && to?.Type===kind));
        const aura=change(TokenZone.Aura),life=change(TokenZone.Life);
        if(!aura && !life)break;
        if(!segment || segment.actor!==actor || segment.target!==target || segment.card!==source){
          flush();segment={actor,target,card:source,aura:0,life:0,first:a.index,last:a.index};
        }
        segment.last=a.index;segment.aura+=aura;segment.life+=life;
        break;
      }
      case ActionType.MoveCard:{
        const from=cardZones.get(p.OriginZoneId),to=cardZones.get(p.TargetZoneId);
        for(const id of p.CardIds??[]){
          if(a.ActionReason===GameReason.BasicActionCost && basics.has(g) && from?.Type===CardZone.Hand &&
             to?.Type===CardZone.Fold && from.PlayerId===to.PlayerId){
            events.push({first:a.index,last:a.index,kind:'cover',side:side(from.PlayerId),target:null,instance:id,key:names[id]??null,aura:0,life:0});
          }
          if(from?.Type===CardZone.FieldUsing && to?.Type!==CardZone.FieldUsing) close(stack.findLastIndex(f=>["play","pending"].includes(f.scope)&&f.card===id));
        }
        break;
      }
      case ActionType.ChangePhase:
      case ActionType.RecordGameEnd:
        flush();stack.length=0;break;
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
