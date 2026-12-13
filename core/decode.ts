import {unpack} from './msgpack.ts';
import {statistics} from './statistics.ts';
import numeric from '../data/card-ids.json' with {type:'json'};
import printed from '../data/card-types.json' with {type:'json'};

export function decodeReplay(bytes:Uint8Array, hash:string) {
  const raw=unpack(bytes);
  if(!Number.isSafeInteger(raw?.Time) || (!('Result' in raw) && !raw.IsInterrupted && !raw.IsDraw)) throw new Error('Invalid replay header');
  const init=raw.InitData??{}, records:any[]=raw.Records??[], local=raw.LocalPlayerId, other=local===1?2:1;
  const players:any[]=init.PlayersData??[];
  const ids=(list:number[]=[])=>[...list].sort((a,b)=>a-b).join(',');
  const myCandidates=ids(raw.CharaIds), opponentCandidates=ids(raw.OpponentCharaIds);
  const mine=ids(players.find(p=>p.ID===local)?.CharaIds)||myCandidates;
  const opponent=ids(players.find(p=>p.ID===other)?.CharaIds)||opponentCandidates;
  function draft(trio:string,pair:string) {
    const t=trio.split(','),p=pair.split(',');
    return t.length===3 && new Set(t).size===3 && t.every(x=>Number(x)>0) && p.length===2 && p[0]!==p[1] && p.every(x=>t.includes(x));
  }
  const cards:any[]=records.find(r=>r.GameState?.CardsStatus?.length)?.GameState.CardsStatus??[];
  const names=init.AllCardsData??{}, zones:any[]=init.CardZones??[];
  const incomplete=new Set<number>();
  function group(owner:number,type:number):string[] {
    const z=zones.find(z=>z.PlayerId===owner && z.Type===type);
    if(!z){incomplete.add(owner);return [];}
    const ids=owner===local && type===257?init.SelectedCards??[]:z.Cards??[];
    const direct=ids.map((id:number)=>names[id]).filter(Boolean);
    if(direct.length && direct.length===ids.length)return direct;
    const resolved=cards.filter(c=>c.OwnerId===owner && c.Zone===z.ID && names[c.ID]).map(c=>names[c.ID]);
    if(resolved.length!==(z.Cards??[]).length)incomplete.add(owner);
    return direct.length>resolved.length?direct:resolved;
  }
  let otherNormal=group(other,257),otherSpecial=group(other,261);
  const fromBot=!otherNormal.length && !otherSpecial.length && raw.MatchSetting?.AiScript && raw.MatchSetting?.BotCardList?.length;
  let unclassified:string[]=[];
  if(fromBot){
    const keys=(raw.MatchSetting.BotCardList??[]).map((n:number)=>[4117,0].includes(raw.MatchSetting.Version)?numeric[String(n)]??'#'+n:'#'+n);
    otherNormal=keys.filter((k:string)=>k.includes('_n_'));
    otherSpecial=keys.filter((k:string)=>k.includes('_s_')&&!k.includes('_n_'));
    unclassified=keys.filter((k:string)=>!k.includes('_s_')&&!k.includes('_n_'));
  }
  let first:number|null=null, turn:number|null=null;
  const rebuilds=[0,0];
  const pendingRebuilds=[new Set<number>(),new Set<number>()];
  for(const r of records) {
    const b=r.GameState?.BoardStatus;
    if(b?.Turn>0)turn=b.Turn;
    if(b?.Turn===1 && b.TurnPlayer>0)first=b.TurnPlayer;
    const a=r.Action;
    if(!a || !(local>0) || (a.PlayerId!==local && a.PlayerId!==other))continue;
    const side=a.PlayerId===local?0:1;
    const groups=pendingRebuilds[side];
    if((a.ActionType===1 && a.ActionReason===6)||(a.ActionType===2 && a.ActionReason===10003))groups.add(a.Group);
    if(a.ActionType===3 && groups.delete(a.Group))rebuilds[side]++;
  }
  const normal=group(local,257),special=group(local,261);
  const status=(owner:number,count:number)=>!count?'unknown':incomplete.has(owner)?'partial':'complete';
  const metadata=(owner:number)=>{
    const types:Record<string,number[]|null>={},costs:Record<string,number>={};
    for(const c of cards.filter(c=>c.OwnerId===owner && names[c.ID])){
      const k=names[c.ID],p=printed[k];
      if(Number.isInteger(c.Cost)&&c.Cost>=0)costs[k]=c.Cost;
      if(c.MainType!=null)types[k]=[1,2,3].includes(c.MainType)?[c.MainType,c.SubType??(p?.[0]===c.MainType?p[1]:0)]:null;
    }
    return {types,costs};
  };
  const stats=statistics(raw,cards,numeric);
  const MatchVersion:number|null=Number.isSafeInteger(raw.MatchSetting?.Version)?raw.MatchSetting.Version:null;
  return {Hash:hash,MatchVersion,Mine:mine,Opponent:opponent,
    MyCandidates:myCandidates,OpponentCandidates:opponentCandidates,IsDraft:players.length===2 && draft(myCandidates,mine)&&draft(opponentCandidates,opponent),
    WentFirst:first===null||!(local>0)?null:first===local,Cycle:first===null||!(local>0)||!records.some(r=>r.Action)?null:1+rebuilds[0],FinalTurn:turn,
    Rebuilds:rebuilds,
    Result:raw.IsInterrupted?'Interrupted':raw.IsDraw?'Draw':raw.Result?'Win':'Loss',
    Normal:normal,Special:special,OtherNormal:otherNormal,OtherSpecial:otherSpecial,
    Status:[status(local,normal.length+special.length),fromBot?'botConfig':status(other,otherNormal.length+otherSpecial.length)],
    Unclassified:unclassified,Metadata:[metadata(local),metadata(other)],
    Cards:stats.cards,Unidentified:stats.unidentified,BasicActions:stats.counts,Time:raw.Time};
}
export type Game=ReturnType<typeof decodeReplay>;
