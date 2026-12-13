import {ActionType,GameReason,CardZone,CardMainType,CardSubType,supportsNumericCardIds} from './replay-codes.ts';
import {DRAFT_CANDIDATE_COUNT,SELECTED_GODDESS_COUNT,Side,SIDES,opponentOf} from './game-rules.ts';
import {unpack} from './msgpack.ts';
import {statistics} from './statistics.ts';
import numeric from '../data/card-ids.json' with {type:'json'};
import printed from '../data/card-types.json' with {type:'json'};

const supportedMainTypes=Object.values(CardMainType);

export function decodeReplay(bytes:Uint8Array, hash:string) {
  const raw=unpack(bytes);
  if(!Number.isSafeInteger(raw?.Time) || (!('Result' in raw) && !raw.IsInterrupted && !raw.IsDraw)) throw new Error('Invalid replay header');
  const init=raw.InitData??{}, records:any[]=raw.Records??[], local=raw.LocalPlayerId, other=opponentOf(local);
  const players:any[]=init.PlayersData??[];
  const ids=(list:number[]=[])=>[...list].sort((a,b)=>a-b).join(',');
  const myCandidates=ids(raw.CharaIds), opponentCandidates=ids(raw.OpponentCharaIds);
  const mine=ids(players.find(p=>p.ID===local)?.CharaIds)||myCandidates;
  const opponent=ids(players.find(p=>p.ID===other)?.CharaIds)||opponentCandidates;
  function draft(trio:string,pair:string) {
    const t=trio.split(','),p=pair.split(',');
    return t.length===DRAFT_CANDIDATE_COUNT && new Set(t).size===t.length && t.every(x=>Number(x)>0) &&
      p.length===SELECTED_GODDESS_COUNT && p[0]!==p[1] && p.every(x=>t.includes(x));
  }
  const cards:any[]=records.find(r=>r.GameState?.CardsStatus?.length)?.GameState.CardsStatus??[];
  const names=init.AllCardsData??{}, zones:any[]=init.CardZones??[];
  const incomplete=new Set<number>();
  function group(owner:number,type:CardZone):string[] {
    const z=zones.find(z=>z.PlayerId===owner && z.Type===type);
    if(!z){incomplete.add(owner);return [];}
    const ids=owner===local && type===CardZone.Deck?init.SelectedCards??[]:z.Cards??[];
    const direct=ids.map((id:number)=>names[id]).filter(Boolean);
    if(direct.length && direct.length===ids.length)return direct;
    const resolved=cards.filter(c=>c.OwnerId===owner && c.Zone===z.ID && names[c.ID]).map(c=>names[c.ID]);
    if(resolved.length!==(z.Cards??[]).length)incomplete.add(owner);
    return direct.length>resolved.length?direct:resolved;
  }
  let otherNormal=group(other,CardZone.Deck),otherSpecial=group(other,CardZone.Special);
  const fromBot=!otherNormal.length && !otherSpecial.length && raw.MatchSetting?.AiScript && raw.MatchSetting?.BotCardList?.length;
  let unclassified:string[]=[];
  if(fromBot){
    const keys=(raw.MatchSetting.BotCardList??[]).map((n:number)=>supportsNumericCardIds(raw.MatchSetting.Version)?numeric[String(n)]??'#'+n:'#'+n);
    otherNormal=keys.filter((k:string)=>k.includes('_n_'));
    otherSpecial=keys.filter((k:string)=>k.includes('_s_')&&!k.includes('_n_'));
    unclassified=keys.filter((k:string)=>!k.includes('_s_')&&!k.includes('_n_'));
  }
  let first:number|null=null, turn:number|null=null;
  const rebuilds=SIDES.map(()=>0);
  const pendingRebuilds=SIDES.map(()=>new Set<number>());
  for(const r of records) {
    const b=r.GameState?.BoardStatus;
    if(b?.Turn>0)turn=b.Turn;
    if(b?.Turn===1 && b.TurnPlayer>0)first=b.TurnPlayer;
    const a=r.Action;
    if(!a || !(local>0) || (a.PlayerId!==local && a.PlayerId!==other))continue;
    const side=a.PlayerId===local?Side.Local:Side.Opponent;
    const groups=pendingRebuilds[side];
    if((a.ActionType===ActionType.MoveCard && a.ActionReason===GameReason.ShuffleDeck) ||
       (a.ActionType===ActionType.MoveToken && a.ActionReason===GameReason.ShuffleDeckDamage))groups.add(a.Group);
    if(a.ActionType===ActionType.ShuffleDeck && groups.delete(a.Group))rebuilds[side]++;
  }
  const normal=group(local,CardZone.Deck),special=group(local,CardZone.Special);
  const status=(owner:number,count:number)=>!count?'unknown':incomplete.has(owner)?'partial':'complete';
  const metadata=(owner:number)=>{
    const types:Record<string,number[]|null>={},costs:Record<string,number>={};
    for(const c of cards.filter(c=>c.OwnerId===owner && names[c.ID])){
      const k=names[c.ID],p=printed[k];
      if(Number.isInteger(c.Cost)&&c.Cost>=0)costs[k]=c.Cost;
      if(c.MainType!=null)types[k]=supportedMainTypes.includes(c.MainType)
        ? [c.MainType,c.SubType??(p?.[0]===c.MainType?p[1]:CardSubType.None)] : null;
    }
    return {types,costs};
  };
  const stats=statistics(raw,cards,numeric);
  const MatchVersion:number|null=Number.isSafeInteger(raw.MatchSetting?.Version)?raw.MatchSetting.Version:null;
  return {Hash:hash,MatchVersion,Mine:mine,Opponent:opponent,
    MyCandidates:myCandidates,OpponentCandidates:opponentCandidates,IsDraft:players.length===SIDES.length && draft(myCandidates,mine)&&draft(opponentCandidates,opponent),
    WentFirst:first===null||!(local>0)?null:first===local,Cycle:first===null||!(local>0)||!records.some(r=>r.Action)?null:1+rebuilds[Side.Local],FinalTurn:turn,
    Rebuilds:rebuilds,
    Result:raw.IsInterrupted?'Interrupted':raw.IsDraw?'Draw':raw.Result?'Win':'Loss',
    Normal:normal,Special:special,OtherNormal:otherNormal,OtherSpecial:otherSpecial,
    Status:[status(local,normal.length+special.length),fromBot?'botConfig':status(other,otherNormal.length+otherSpecial.length)],
    Unclassified:unclassified,Metadata:[metadata(local),metadata(other)],
    Cards:stats.cards,Unidentified:stats.unidentified,BasicActions:stats.counts,Time:raw.Time};
}
export type Game=ReturnType<typeof decodeReplay>;
