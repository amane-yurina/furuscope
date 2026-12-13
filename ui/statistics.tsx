import React,{useState} from 'react';
import {SELECTED_GODDESS_COUNT} from '../core/game-rules.ts';
import type {Game} from '../core/decode.ts';
import {barSeries,groupedBars,filterGroups,parentMetric,type Metric,type Tab,type BarGroup} from './metrics.ts';

type Display={
  t:(key:string)=>string;
  face:(id:number)=>React.ReactNode;
  name:(id:number)=>string;
  cardLabel:(game:Game,key:string)=>React.ReactNode;
};
export type StatisticsView={game:Game,tab:Tab,enabled:Metric[]};
type Props=Display & {game?:Game,loading:boolean,onExport:(view:StatisticsView)=>void};

const resultLabels={Win:'exportVictory',Loss:'exportDefeat',Draw:'resultDraw',Interrupted:'resultInterrupted'};
const label=(tab:Tab,key:Metric)=>key==='usesStat'&&tab==='goddess'?'cardUsesStat':key;

export function StatisticsGraph({game,tab,enabled,t,face,name,cardLabel}:Display & StatisticsView){
  function identity(row:BarGroup,pair:number[]){
    if(row.card!==undefined)return cardLabel(game,row.card);
    const ids=row.goddess!==undefined?[row.goddess]:pair;
    const title=ids.map(name).join(' / ');
    return <span className={ids.length===SELECTED_GODDESS_COUNT?'pair-face':''} role="img" title={title} aria-label={title}>
      {ids.map(id=><React.Fragment key={id}>{face(id)}</React.Fragment>)}
    </span>;
  }
  const {sides,max}=groupedBars(game,tab,enabled);
  return <>
    <div className={'match-result '+game.Result}>{t(resultLabels[game.Result])}</div>
    {enabled.length?<section className={'graph '+tab}>
      {sides.map((rows,side)=>{
        const pair=(side?game.Opponent:game.Mine).split(',').map(Number);
        return <div key={side} className={side?'opponent-bars':'my-bars'}>
          <b>{t(tab==='card'?(side?'opponentCard':'myCard'):(side?'opponentPlayer':'localPlayer'))}</b>
          {rows.map(row=><div className="bar-row" key={row.card??row.goddess??'combined'}>
            <div className="bar-label">{identity(row,pair)}</div>
            <div className="series">{barSeries(row,enabled).map(({key,value,joined,child})=>
              <div className={'sub-bar'+(joined?' joined':'')+(child?' child':'')} key={key}>
                <span>{t(label(tab,key))}</span>
                <div className="bar-track"><i style={{width:value/max*100+'%'}}/><strong>{value}</strong></div>
              </div>
            )}</div>
          </div>)}
          {!rows.length&&<small>{t('noStatRecord')}</small>}
        </div>;
      })}
    </section>:<p>{t('selectStat')}</p>}
  </>;
}

export function Statistics({game,loading,onExport,...display}:Props){
  const {t}=display;
  const [tab,setTab]=useState<Tab>('goddess');
  const [selected,setSelected]=useState<Record<Tab,Metric[]>>({
    goddess:[...filterGroups.goddess[0]],card:[...filterGroups.card[0]]
  });
  const groups:readonly (readonly Metric[])[]=filterGroups[tab];
  const enabled=groups.flat().filter(key=>selected[tab].includes(key));
  function toggle(key:Metric){
    setSelected(prev=>({...prev,[tab]:prev[tab].includes(key)?prev[tab].filter(k=>k!==key):[...prev[tab],key]}));
  }
  return <article className="statistics">
    <h3 className="panel-heading">{t('gameStatistics')}
      {game&&<button className="link" disabled={!enabled.length} onClick={()=>onExport({game,tab,enabled})}>📤 {t('export')}</button>}
    </h3>
    <div className="tabs">{(['goddess','card'] as const).map(key=>
      <button key={key} aria-pressed={tab===key} className={tab===key?'selected':''} onClick={()=>setTab(key)}>{t(key+'Statistics')}</button>)}</div>
    {game?<div className="chart-layout">
      <div className="graphs" key={tab+game.Hash}>
        <StatisticsGraph {...display} game={game} tab={tab} enabled={enabled}/>
      </div>
      <div className={'chart-filters '+tab}>
        {groups.map(group=>
          <div key={group[0]}>{group.map(key=>
            <label className={parentMetric(key)?'child':''} key={key}>
              <input type="checkbox" checked={selected[tab].includes(key)} onChange={()=>toggle(key)}/>{t(label(tab,key))}
            </label>)}</div>)}
      </div>
    </div>:!loading&&<p>{t('noGames')}</p>}
  </article>;
}
