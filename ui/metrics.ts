import type {Game} from '../core/decode.ts';
import type {BasicCounts,CardTotal} from '../core/statistics.ts';

import {baseGoddessId,goddessId,SIDES,type Side} from '../core/game-rules.ts';

const damage=['damageStat','lifeStat','auraStat'] as const;
const actions=['actionsStat','advance','retreat','recover','focus','breakaway'] as const;
const cards=['usesStat','coversStat'] as const;
export const filterGroups={
  goddess:[damage,actions,[...cards,'rebuildsStat']],
  card:[damage,cards]
} as const;
export type Tab=keyof typeof filterGroups;
export type Metric=typeof filterGroups.goddess[number][number];
type Identity={card?:string,goddess?:number};
type Bar=Identity & {value:number};
export type BarGroup=Identity & {values:Partial<Record<Metric,number>>};

// Only damage and basic actions have child metrics.
export function parentMetric(key:Metric){
  for(const [parent,...children] of [damage,actions] as const){
    if(children.some(child=>child===key))return parent;
  }
}

export function barSeries(row:BarGroup,enabled:Metric[]){
  let previousGroup:Metric|undefined;
  return enabled.flatMap(key=>{
    const parent=parentMetric(key);
    const child=parent!==undefined&&enabled.includes(parent)&&row.values[parent]!==undefined;
    // Card totals omit zeroes. Fill only selected parts of a visible damage total.
    const value=row.values[key]??(child&&parent==='damageStat'?0:undefined);
    if(value===undefined)return [];
    const group=parent??key;
    const joined=group===previousGroup;
    previousGroup=group;
    return [{key,value,joined,child}];
  });
}

export function groupedBars(game:Game,tab:Tab,enabled:Metric[]){
  let max=1;
  const sides=SIDES.map(side=>{
    const groups=new Map<string|number|undefined,BarGroup>();
    for(const metric of enabled){
      for(const {card,goddess,value} of bars(game,side,tab,metric)){
        // An empty card key is an unidentified card. Only the combined profile has no key.
        const key=card??goddess;
        if(!groups.has(key))groups.set(key,{card,goddess,values:{}});
        groups.get(key)!.values[metric]=value;
        max=Math.max(max,value);
      }
    }
    const rows=[...groups.values()];
    if(tab==='card')rows.sort((a,b)=>{
      for(const key of enabled){
        const diff=(b.values[key]??0)-(a.values[key]??0);
        if(diff)return diff;
      }
      return 0;
    });
    return rows;
  });
  return {sides,max};
}

export function cardGoddess(key:string){
  const [,base,,form]=key.split('_');
  return goddessId(Number(base),Number(form?.match(/^a(\d+)/)?.[1])||0);
}

function cardValue([,,aura,life,uses,covers]:CardTotal,metric:Metric){
  switch(metric){
    case 'damageStat':return aura+life;
    case 'lifeStat':return life;
    case 'auraStat':return aura;
    case 'usesStat':return uses;
    case 'coversStat':return covers;
    default:return 0;
  }
}

export function bars(game:Game,side:Side,tab:Tab,metric:Metric):Bar[]{
  if(metric==='rebuildsStat')return [{value:game.Rebuilds[side]}];
  const counts=game.BasicActions[side];
  if(metric==='actionsStat')return [{value:Object.values(counts).reduce((sum,n)=>sum+n,0)}];
  if(Object.hasOwn(counts,metric))return [{value:counts[metric as keyof BasicCounts]}];

  const rows=[...game.Cards,...game.Unidentified].filter(c=>c[0]===side)
    .map(c=>({card:c[1],value:cardValue(c,metric)})).filter(row=>row.value>0);
  if(tab==='card')return rows.sort((a,b)=>b.value-a.value);
  const result:Bar[]=[{value:rows.reduce((sum,row)=>sum+row.value,0)}];
  if(metric==='usesStat'||metric==='coversStat')return result;

  // Another forms also use cards from the original goddess.
  const pair=(side?game.Opponent:game.Mine).split(',').map(Number);
  for(const goddess of pair)result.push({goddess,value:0});
  for(const {card,value} of rows){
    const id=cardGoddess(card);
    const index=pair.includes(id)?pair.indexOf(id):pair.findIndex(n=>baseGoddessId(n)===baseGoddessId(id));
    if(index>=0)result[index+1].value+=value;
  }
  return result;
}
