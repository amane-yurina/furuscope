import React,{useState,useEffect,useLayoutEffect,useRef,useMemo} from 'react';
import {createRoot} from 'react-dom/client';
import {toJpeg} from 'html-to-image';
import translations from '../data/strings.json';
import goddesses from '../data/goddesses.json';
import titles from '../data/card-names.json';
import printed from '../data/card-types.json';
import type {Game} from '../core/replay.ts';
import {anotherForm,baseGoddessId,DRAFT_CANDIDATE_COUNT,SIDES,type Side} from '../core/game-rules.ts';
import {CardMainType,CardSubType} from '../core/replay-codes.ts';
import {ZOOM_LEVELS} from './preferences.ts';
import {journal as api} from './journal.ts';
import {matchesFilters} from './library.ts';
import {useUpdates} from './updates.tsx';
import {Statistics,StatisticsGraph,type StatisticsView} from './statistics.tsx';
import {cardGoddess} from './metrics.ts';
const credit='ふるよに再演コモンズ/BakaFire,TOKIAME';
const palette:Record<number,string>={
  0:'transparent',
  [CardMainType.Attack]:'#b9100f',
  [CardMainType.Enhance]:'#099f32',
  [CardMainType.Action]:'#635bd8',
};
const INNEALRA_ID=26;
// Catalog index zero is reserved.
const filterIds=goddesses.ko.map((_,id)=>id).slice(1);
const exportWidthPx={statistics:640,bothDecks:832,singleDeck:420};
const jpegOptions={quality:.92,pixelRatio:2,backgroundColor:'white'};
const previewLayout={marginPx:4,maxLeft:.68,offsetX:.27,maxTop:.2};
const MS_PER_SECOND=1000;
const MS_PER_DAY=24*60*60*MS_PER_SECOND;
const onWindows=navigator.userAgent.includes('Windows');
function TitleBar({options,label}:{options?:()=>void,label:(key:string)=>string}){
  const win=window.__TAURI__.window.getCurrentWindow();
  return <header className="titlebar">
    <strong className={'title-drag'+(onWindows?'':' mac-title')} data-tauri-drag-region>
      <img className="title-icon" src="sakura-transparent.svg" alt=""/>
      {label('title')}
    </strong>
    {options&&<button onClick={options}>⚙ {label('options')}</button>}
    {onWindows&&<div className="window-controls">
      <button aria-label={label('minimizeWindow')} title={label('minimizeWindow')} onClick={()=>win.minimize()}>─</button>
      <button aria-label={label('toggleWindow')} title={label('toggleWindow')} onClick={()=>win.toggleMaximize()}>□</button>
      <button className="window-close" aria-label={label('close')} title={label('close')} onClick={()=>win.close()}>×</button>
    </div>}
  </header>;
}
declare const SHARING_DEBUG:boolean;
function SharingLog(){
  const [value,set]=useState(()=>api.debug!.snapshot());
  const area=useRef<HTMLTextAreaElement>(null);
  useEffect(()=>{if(area.current)area.current.scrollTop=area.current.scrollHeight;},[value.text]);
  useEffect(()=>api.debug!.listen(()=>set(api.debug!.snapshot())),[]);
  return <>
    <p>Account ID: {value.account??'unavailable'}</p>
    <textarea ref={area} readOnly aria-label="Sharing log" rows={10} style={{width:'100%'}} value={value.text}/>
  </>;
}
type ExportTarget={kind:'deck',game:Game,side?:Side}|{kind:'statistics',view:StatisticsView};
function App(){
  const [state,update]=useState<any>(null),[filters,filter]=useState<number[]>([]),[key,select]=useState(''),[hash,open]=useState('');
  const updates=useUpdates(onWindows&&!!state);
  const [options,settings]=useState(false),[error,fail]=useState(''),[preview,hover]=useState<any>(null);
  const [share,exportGame]=useState<ExportTarget|null>(null),sheet=useRef<HTMLDivElement>(null);
  const run=(job:Promise<any>)=>job.catch(e=>fail(String(e.message??e)));
  useEffect(()=>{
    if(state?.showSharingPrompt)run(api.sharingPromptShown());
  },[state?.showSharingPrompt]);
  const selectedGroup=useRef<HTMLButtonElement>(null),selectedMatch=useRef<HTMLDivElement>(null);
  useEffect(()=>{
    let initialSelection=true;
    const reload=(added?:Game)=>run(api.state().then(next=>{
      update(next);
      // Later batches can sort ahead of the first replay already on screen.
      const target=added??(initialSelection?next.games[0]:undefined);
      if(!target)return;
      initialSelection=false;
      if(added)filter(current=>matchesFilters(added,current)?current:[]);
      select(target.MyCandidates);
      open(target.Hash);
      hover(null);
    }));
    const stop=api.changed(reload);
    reload();
    return stop;
  },[]);
  useLayoutEffect(()=>{
    if(!hash)return;
    selectedGroup.current?.scrollIntoView({block:'nearest'});
    selectedMatch.current?.scrollIntoView({block:'nearest'});
  },[hash]);
  const groups=useMemo(()=>{
    const result=new Map<string,Game[]>();
    for(const game of state?.games??[]){
      if(!matchesFilters(game,filters))continue;
      if(!result.has(game.MyCandidates))result.set(game.MyCandidates,[]);
      result.get(game.MyCandidates)!.push(game);
    }
    return result;
  },[state?.games,filters]);
  const activeKey=groups.has(key)?key:groups.keys().next().value, games=groups.get(activeKey)??[],game=games.find(g=>g.Hash===hash)??games[0];
  useEffect(()=>{
    if(state?.lang&&(game||!state.replayLoading))api.selectArtwork(game);
  },[state?.lang,game,state?.replayLoading]);
  if(!state)return <><TitleBar label={k=>translations.en[k]}/><p>{error||'…'}</p></>;
  const pref=state.settings,code=state.lang,index=['ko','ja','en'].indexOf(code);
  const t=(k:string,...args:any[])=>(translations[code][k]??k).replace(/\{(\d+)\}/g,(_,i)=>String(args[+i]));
  const art=(key:string)=>api.art(key,code,null).url;
  const progress=[state.artStatus==='imagesReady'&&state.koreanStatus?null:t(state.artStatus,state.downloadMB),
    state.koreanStatus&&t(state.koreanStatus,state.koreanDone,state.koreanTotal)].filter(Boolean).join(' · ');
  function name(id:number){
    const form=anotherForm(id);
    return (goddesses[code][baseGoddessId(id)]??String(id))+(form>0?' A'+form:'');
  }
  function face(id:number){
    const baseId=baseGoddessId(id),form=anotherForm(id);
    const portrait='portrait_'+String(baseId).padStart(2,'0');
    const url=(form>0 && art(portrait+'_a'+form))||art(portrait+(baseId===INNEALRA_ID?'_o1':''));
    return url?<img className="face" src={url} alt=""/>:<span className="face">{name(id).slice(0,1)}</span>;
  }
  function names(list:string,active=list){return <span className="names">{list.split(',').map(n=><span key={n} className={active.split(',').includes(n)?'':'dim'}>{face(+n)} {name(+n)}</span>)}</span>;}
  function dot(pair:number[]=[]){const [a,b]=pair;return <i className="dot" style={{border:a?'':'1px solid #778',background:b?'linear-gradient(120deg,'+palette[a]+' 50%,'+(b===CardSubType.Reaction?'#c326c4':'#fdf8b4')+' 50%)':palette[a]}}/>;}
  function typeOf(g:Game,k:string,side:Side){
    const types=g.Metadata[side].types;
    return (Object.hasOwn(types,k)?types[k]:printed[k])??[];
  }
  function cardProps(g:Game,k:string){
    const {url,edition}=api.art(k,code,g.MatchVersion);
    return {
      url,
      title:[titles[k]?.[index]||k,k,...(edition?[t('otherArtwork')+' · '+edition]:[])].join('\n'),
      onMouseEnter:(e:React.MouseEvent)=>{
        if(share)return;
        const rect=e.currentTarget.getBoundingClientRect();
        const {marginPx,maxLeft,offsetX,maxTop}=previewLayout;
        hover({key:k,version:g.MatchVersion,
          left:Math.max(marginPx,Math.min(innerWidth*maxLeft,rect.left-innerWidth*offsetX)),
          top:Math.max(marginPx,Math.min(innerHeight*maxTop,rect.top))});
      },
      onMouseLeave:()=>hover(null)
    };
  }
  function cardLabel(g:Game,k:string){
    if(!k)return <><span className="face">?</span><span>{t('unidentified')}</span></>;
    const {url,...props}=cardProps(g,k);
    return <div className="chart-card" {...props}>
      {url?<img src={url} alt=""/>:face(cardGoddess(k))}<span>{titles[k]?.[index]||k}</span></div>;
  }
  function strip(g:Game,k:string,i:number,side:Side,value?:number|string){
    const {url,...props}=cardProps(g,k);
    return <div key={k+i} className="strip" {...props}>
      {face(cardGoddess(k))}<div className="caption" style={{backgroundImage:'linear-gradient(90deg,#000d,transparent)'+(url?',url('+url+')':'')}}>
      {dot(typeOf(g,k,side))}<strong>{titles[k]?.[index]||k}</strong>{value!==undefined&&<span className="cost">{value}</span>}</div></div>;
  }
  function deck(g:Game,side:Side,exporting=false,both=false){
    const active=side?g.Opponent:g.Mine,trio=side?g.OpponentCandidates:g.MyCandidates;
    const heading=both?[...active.split(','),...trio.split(',').filter(n=>!active.split(',').includes(n))].join(','):active;
    return <div key={side}><div>
      {!exporting&&<b>{t(side?'opponentCard':'myCard')}</b>}
      {both&&<b>{t(side?'other':'mine')}</b>}<div className="deckhead">{names(heading,active)}{!exporting&&<button className="link" onClick={()=>exportGame({kind:'deck',game:g,side})}>📤 {t('export')}</button>}</div>
      {g.Status[side]!=='complete'&&<small>{t(g.Status[side])}</small>}</div>
      {[
        {kind:'normal',cards:side?g.OtherNormal:g.Normal},
        {kind:'special',cards:side?g.OtherSpecial:g.Special},
        ...(side&&g.Unclassified.length?[{kind:'unknown',cards:g.Unclassified}]:[])
      ].map(({cards,kind})=>{
        const counts=new Map<string,number>();for(const k of cards){const p=JSON.stringify(typeOf(g,k,side));counts.set(p,(counts.get(p)||0)+1);}
        return <section key={kind}><div className="section">{t(kind)}<small>{[...counts].map(([p,n])=><span key={p}>{dot(JSON.parse(p))} {n} </span>)}</small></div>
          <div>{cards.map((k,i)=>strip(g,k,i,side,kind==='special'?(g.Metadata[side].costs[k]??'?'):undefined))}</div></section>;})}</div>;
  }
  async function sendImage(copy:boolean){
    const node=sheet.current!;
    await Promise.all([...node.querySelectorAll('img')].map(img=>img.decode().catch(()=>{})));
    const image=await toJpeg(node,jpegOptions);
    await api.export(image,copy);exportGame(null);
  }
  function days(ts:number){const date=new Date(ts*MS_PER_SECOND),now=new Date(),day=(d:Date)=>Date.UTC(d.getFullYear(),d.getMonth(),d.getDate());return Math.max(0,(day(now)-day(date))/MS_PER_DAY);}
  const outcome=(g:Game)=>t(({Win:'win',Loss:'loss',Draw:'draw',Interrupted:'interrupt'})[g.Result]);
  const save=(v:object)=>run(api.settings(v));
  const graphDisplay={t,face,name,cardLabel};
  const previewUrl=preview&&api.art(preview.key,code,preview.version).url;
  return <div className="app-window">
    <TitleBar options={()=>settings(true)} label={t}/>
    {!options&&!share&&updates(code,false)}
    <nav><button onClick={()=>run(api.files())}>↧ {t('import')}</button><button onClick={()=>run(api.folder())}>▱ {t('folder')}</button><button onClick={()=>run(api.refresh())}>↻ {t('refresh')}</button><small className="nav-status">{progress}</small></nav>
    {error&&<button className="error" onClick={()=>fail('')}>{error} ×</button>}
    <div className="columns"><article><div className="filters"><button className={!filters.length?'picked':''} onClick={()=>filter([])}>ALL</button>
    {filterIds.map(id=><button key={id} title={name(id)} aria-label={name(id)} className={filters.includes(id)?'picked':filters.length?'dim':''} onClick={()=>filter(filters.includes(id)?filters.filter(n=>n!==id):[...filters,id].slice(-DRAFT_CANDIDATE_COUNT))}>{face(id)}</button>)}</div>
    {[...groups].map(([k,items])=>{const w=items.filter(x=>x.Result==='Win').length,l=items.filter(x=>x.Result==='Loss').length;
      return <button key={k} ref={k===activeKey?selectedGroup:null} className={'row line '+(k===activeKey?'selected':'')} onClick={()=>{select(k);open(items[0].Hash);}}>{names(k)}<b className="right">{w}-{l}</b><i className="ring" style={{background:w+l?'conic-gradient(#86d0d3 '+(w/(w+l)*100)+'%,#ca8887 0)':'#dfe7e7'}}/></button>;})}
    {state.replayLoading?<span className="replay-spinner" role="status" aria-label={t('loadingReplays')}/>:!groups.size&&t('noGames')}</article>
    <div className="middle"><article className="deck-info" key={game?.Hash}><h3 className="panel-heading">{t('deckInfo')}
      {game&&<button className="link" onClick={()=>exportGame({kind:'deck',game})}>📤 {t('export')}</button>}
    </h3>
    {game?<div className="two">{SIDES.map(side=>deck(game,side))}</div>:!state.replayLoading&&t('noGames')}</article>
    <article className="history"><h3>{t('myGames')}</h3>{games.map(g=><div tabIndex={0} role="button" key={g.Hash} ref={g===game?selectedMatch:null} className={'row '+(g===game?'selected':'')} onKeyDown={e=>{if(e.key==='Enter')open(g.Hash);}} onClick={()=>open(g.Hash)}>
    <div className="line"><span>vs.</span>{names(g.OpponentCandidates,g.Opponent)}<small className="right">{t(days(g.Time)===1?'oneDayAgo':'daysAgo',days(g.Time))}</small></div>
    <span className="sub">{g.WentFirst===null?'?':t(g.WentFirst?'wentFirst':'wentSecond')} · {t('cycleTurn',g.Cycle??'?',g.FinalTurn??'?')} · {outcome(g)}</span></div>)}</article></div>
    <Statistics game={game} loading={state.replayLoading} {...graphDisplay} onExport={view=>exportGame({kind:'statistics',view})}/></div>
    {previewUrl&&!share&&<img className="hovercard" src={previewUrl} style={{left:preview.left,top:preview.top}}/>}
    {state.showSharingPrompt&&<div className="modal"><div className="dialog"><h3>{t('replaySharingQuestion')}</h3>
      <p>{t('replaySharingPurpose')}</p><p>{t('replaySharingOptional')}</p><button onClick={()=>run(api.link('privacy'))}>{t('replaySharingPrivacy')}</button>
      <div className="actions">
        <button onClick={()=>save({ShareReplays:false})}>{t('replaySharingSkip')}</button>
        <button onClick={()=>save({ShareReplays:true})}>{t('replaySharingAccept')}</button>
      </div></div></div>}
    {options&&<div className="modal"><div className="dialog"><h3>{t('options')}</h3><label>{t('language')}<select value={pref.Language} onChange={e=>save({Language:e.target.value})}>{['system','ko','ja','en'].map((v,i)=><option key={v} value={v}>{[t('systemLanguage'),'한국어','日本語','English'][i]}</option>)}</select></label>
      <label>{t('zoom')}<select value={pref.Zoom} onChange={e=>save({Zoom:+e.target.value})}>{ZOOM_LEVELS.map(n=><option key={n} value={n}>{n}%</option>)}</select></label>
      {state.overlayAvailable&&<div className="sharing-option">
        <label><input type="checkbox" checked={pref.OverlayEnabled===true} onChange={e=>save({OverlayEnabled:e.target.checked})}/>{t('overlayEnable')}</label>
        {pref.OverlayEnabled&&state.overlayUnsupported&&<small>{t('overlayUnsupported')}</small>}
      </div>}
      {updates(code,true)}
      <div className="sharing-option">
        <label><input type="checkbox" checked={pref.ShareReplays===true} onChange={e=>save({ShareReplays:e.target.checked})}/>{t('replaySharingEnable')}</label>
        <a href="https://furuscope.com/policies/privacy" onClick={e=>{e.preventDefault();run(api.link('privacy'));}}>({t('privacyStatement')})</a>
      </div>
      <small>{progress}</small>
      <button onClick={()=>run(api.link('commons'))}>{credit}</button>
      {code==='ko'&&<button onClick={()=>run(api.link('yonicodex'))}>한국어 카드 이미지 · YoniCodex</button>}
      {SHARING_DEBUG&&<SharingLog/>}
      <div className="option-links">
        <a href="https://furuscope.com" onClick={e=>{e.preventDefault();run(api.link('website'));}}>furuscope.com</a>
        <a href="https://discord.gg/sTQfu8MAjR" onClick={e=>{e.preventDefault();run(api.link('discord'));}}>Join our Discord and report bug</a>
      </div>
      <p><button onClick={()=>settings(false)}>{t('close')}</button></p></div></div>}
    {share&&<><div className="modal"><div className="dialog actions"><button onClick={()=>run(sendImage(true))}>{t('copyImage')}</button><button onClick={()=>run(sendImage(false))}>{t('saveJpeg')}</button><button onClick={()=>exportGame(null)}>{t('close')}</button></div></div>
    <div className="export" aria-hidden="true"><div ref={sheet} className="sheet" style={{width:share.kind==='statistics'?exportWidthPx.statistics:share.side===undefined?exportWidthPx.bothDecks:exportWidthPx.singleDeck}}>
      {share.kind==='statistics'?<>
        <h3>{t(share.view.tab+'Statistics')}</h3>
        <StatisticsGraph {...graphDisplay} {...share.view}/>
      </>:<div className={share.side===undefined?'two':''}>{(share.side===undefined?SIDES:[share.side]).map(s=>deck(share.game,s,true,share.side===undefined))}</div>}
      <footer><b>furuscope.com</b><small>{credit}{code==='ko'?' · YoniCodex':''}</small></footer>
    </div></div></>}
  </div>;
}
createRoot(document.getElementById('root')!).render(<App/>);
