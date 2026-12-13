import translations from '../data/strings.json';
import {cardName,deckRows,overlayKeys,revealedNames,type OverlayCards} from './overlay-cards.ts';

const native=window.__TAURI__;
const panel=document.querySelector('main')!;
const overlay=native.window.getCurrentWindow();
const isZonePopup=overlay.label==='overlay-hand';
let zone:'hand'|'deck'|null=null;
const isDeck=overlay.label==='overlay-deck';
let heightLimit=Infinity;
let cards:OverlayCards|null=null;
let lang:keyof typeof translations|undefined;
let current:string|null=null;
let pointer:{x:number,y:number}|undefined;
function checkHover(){
  const target=pointer&&!panel.hidden?document.elementFromPoint(pointer.x,pointer.y):null;
  const key=target?.closest<HTMLElement>('[data-key]')?.dataset.key??null;
  if(current===key)return;
  current=key;
  void native.event.emit('overlay-preview',{source:overlay.label,key});
}

function eyeOffIcon(label:string){
  const ns='http://www.w3.org/2000/svg';
  const icon=document.createElementNS(ns,'svg');
  icon.setAttribute('class','visibility');
  icon.setAttribute('viewBox','0 0 24 24');
  icon.setAttribute('role','img');
  icon.setAttribute('aria-label',label);
  const path=document.createElementNS(ns,'path');
  path.setAttribute('fill','none');
  path.setAttribute('stroke','currentColor');
  path.setAttribute('stroke-width','2');
  path.setAttribute('stroke-linecap','round');
  path.setAttribute('stroke-linejoin','round');
  path.setAttribute('d','M3 3l18 18M6.4 6.4Q3 8.6 1.5 12Q6 20 12 20Q15 20 17.6 17.6M10 4.2Q17 3 22.5 12Q21.5 14 20 15.5M9.5 9.5a3.54 3.54 0 0 0 5 5');
  icon.append(path);
  return icon;
}

function line(tag:string,text:string,kind='',parent:HTMLElement=panel){
  const el=document.createElement(tag);
  el.className=kind;
  el.textContent=text;
  parent.append(el);
  return el;
}

function fit(){
  if(panel.hidden)return;
  const limit=Math.floor(Math.min(screen.availHeight*.85,heightLimit/devicePixelRatio));
  panel.style.zoom='1';
  panel.style.maxHeight='none';
  const zoom=Math.max(.65,Math.min(1,limit/panel.offsetHeight));
  panel.style.zoom=String(zoom);
  panel.style.maxHeight=Math.floor(limit/zoom)+'px';
  const height=Math.ceil(panel.getBoundingClientRect().height);
  const width=isZonePopup?340:220;
  if(innerWidth!==width||innerHeight!==height)void overlay.setSize(new native.dpi.LogicalSize(width,height));
}

function render(){
  panel.replaceChildren();
  panel.hidden=!cards||!lang;
  if(!cards||!lang){pointer=undefined;checkHover();return;}
  document.documentElement.lang=lang;
  const t=translations[lang];
  if(isZonePopup){
    const candidates=zone&&cards[zone];
    if(!candidates?.size){panel.hidden=true;return;}
    panel.className='zone-popup';
    line('h1',zone==='deck'?t.overlayOpponentDeck:t.overlayHand);
    const columns=line('article','','columns');
    for(const kind of ['guaranteed','possible'] as const){
      const column=line('section','','',columns);
      line('h2',t[kind],kind,column);
      const names=new Set(candidates[kind].map(key=>cardName(key,lang!)));
      if(!names.size)line('div','—','',column);
      for(const name of names)line('div',name,'',column);
    }
  }else if(isDeck){
    line('h1',t.overlayDeck);
    for(const kind of ['normal','special'] as const){
      line('h2',t[kind],kind);
      const rows=deckRows(cards.initialDeck,kind);
      if(!rows.length)line('div','—');
      for(const row of rows){
        const el=line('div','','deck-row');
        el.dataset.key=row.key;
        const name=line('span',cardName(row.key,lang),row.dim?'name dim':'name',el);
        if(row.revealed){
          name.classList.add('revealed');
          el.setAttribute('aria-label',name.textContent+' · '+t.overlayRevealed);
        }else{
          el.append(eyeOffIcon(t.overlayHidden));
        }
      }
    }
  }else{
    const groups=revealedNames(cards.keys,lang);
    line('h1',t.overlayTitle);
    for(const kind of ['normal','special','other'] as const){
      const names=groups[kind];
      if(kind==='other'&&!names.size)continue;
      line('h2',kind==='other'?t.overlayOther:t[kind],kind);
      if(!names.size)line('div','—');
      for(const [name,key] of names)line('div',name).dataset.key=key;
    }
  }
  fit();
  checkHover();
}

async function startList(){
  for(const type of ['mousedown','click','auxclick','dblclick','contextmenu','dragstart','selectstart']){
    document.addEventListener(type,event=>event.preventDefault());
  }
  panel.addEventListener('mousemove',event=>{
    pointer={x:event.clientX,y:event.clientY};
    checkHover();
  });
  panel.addEventListener('mouseleave',()=>{pointer=undefined;checkHover();});
  panel.addEventListener('scroll',checkHover);
  window.addEventListener('resize',fit);
  if(isZonePopup)await native.event.listen('overlay-zone',({payload})=>{
    zone=payload;
    render();
  });
  await native.event.listen('overlay-limit',({payload})=>{heightLimit=payload;fit();});
  await native.event.listen('overlay-art',({payload})=>{
    if(lang!==payload.lang){
      lang=payload.lang;
      render();
    }
  });
  if(overlay.label==='overlay')await native.event.listen('overlay-art-ready',()=>native.event.emit('overlay-keys',overlayKeys(cards)));
  await native.event.listen('overlay-cards',({payload})=>{
    cards=payload??null;
    if(!cards)lang=undefined;
    if(overlay.label==='overlay')void native.event.emit('overlay-keys',overlayKeys(cards));
    render();
  });
  await native.event.emit('overlay-ready');
}

async function startPreview(){
  let generation=0;
  let source:string|undefined,key:string|null=null,url:string|null=null;
  let urls:Record<string,string|null>={};
  function refresh(){
    const next=key?urls[key]??null:null;
    if(next===url)return;
    url=next;
    const request=++generation;
    if(!next){
      document.body.replaceChildren();
      void native.event.emit('overlay-ratio',0);
      return;
    }
    const image=new Image();
    image.onerror=()=>{
      if(request!==generation)return;
      url=null;
      document.body.replaceChildren();
      void native.event.emit('overlay-ratio',0);
    };
    image.onload=()=>{
      if(request!==generation||!image.naturalWidth)return;
      document.body.replaceChildren(image);
      void native.event.emit('overlay-ratio',image.naturalHeight/image.naturalWidth);
    };
    image.src=next;
  }
  await native.event.listen('overlay-art',({payload})=>{
    urls=payload.urls;
    refresh();
  });
  await native.event.listen('overlay-preview',({payload})=>{
    if(!payload.key&&payload.source!==source)return;
    if(key&&key!==payload.key){
      key=null;
      refresh();
    }
    source=payload.source;
    key=payload.key;
    refresh();
  });
  await native.event.emit('overlay-preview-ready');
}

if(overlay.label==='overlay-preview')void startPreview();
else void startList();
