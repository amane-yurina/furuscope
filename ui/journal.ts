import {ReplayLibrary,type ReplayInventory} from './library.ts';
import {indexArt} from './art-index.ts';
import {ReplaySharing} from './sharing.ts';
import type {Game} from '../core/decode.ts';
const native=window.__TAURI__;
const invoke=native.core.invoke;
declare const SHARING_DEBUG:boolean;
function createLog(){
  let account:string|undefined;
  const lines:string[]=[],events=new EventTarget();
  return {
    write(message:string,id?:string){
      if(id)account=id;
      lines.push('['+new Date().toTimeString().slice(0,8)+'] '+message);
      if(lines.length>1000)lines.shift();
      events.dispatchEvent(new Event('log'));
    },
    snapshot:()=>({account,text:lines.join('\n')}),
    listen(fn:()=>void){events.addEventListener('log',fn);return ()=>events.removeEventListener('log',fn);}
  };
}
const debug=SHARING_DEBUG?createLog():undefined;
const sharing=new ReplaySharing(newKey=>invoke('sharing_key',{newKey:newKey??null}),localStorage,fetch,debug?.write);
let config:any, games:Game[]=[], artwork=indexArt([]),artStatus='load',downloadMB=0;
let showSharingPrompt=false;
type ChangeListener=(added?:Game)=>void;
const listeners=new Set<ChangeListener>();
const notify=(added?:Game)=>listeners.forEach(fn=>fn(added));
const library=new ReplayLibrary();
const worker=new Worker('worker.js');
function analyze(bytes:ArrayBuffer):Promise<Game>{
  return new Promise((resolve,reject)=>{
    worker.onmessage=({data})=>data.error?reject(Error(data.error)):resolve(data.game);
    worker.onerror=e=>reject(Error(e.message));
    worker.postMessage(bytes,[bytes]);
  });
}
const read=(path:string):Promise<ArrayBuffer>=>invoke('read_replay',{path});
let loadingCount=0;
function beginLoading(){
  if(++loadingCount===1)notify();
  return ()=>{if(--loadingCount===0)notify();};
}
async function scan(){
  let finish:(()=>void)|undefined;
  try {
    const files:ReplayInventory=await invoke('inventory');
    const {sorted,sources,added}=await library.scan(files,async path=>{
      finish??=beginLoading();
      return analyze(await read(path));
    },partial=>{
      games=partial;
      notify();
    });
    if(games.length!==sorted.length||games.some((g,i)=>g.Hash!==sorted[i].Hash)){games=sorted;notify(added);}
    if(config.settings.ShareReplays===true)void sharing.sync(new Map(sorted.map(g=>[g.Hash,sources.get(g.Hash)!])),read);
  } finally { finish?.(); }
}
let queue=Promise.resolve();
function enqueueScan(){queue=queue.catch(()=>{}).then(scan);return queue;}
async function refresh(){
  const finish=beginLoading();
  try {await enqueueScan();} finally {finish();}
}
async function importFiles(paths:string[]|null){
  const finish=beginLoading();
  try {await invoke('import_files',{paths});await enqueueScan();} finally {finish();}
}
let installing:Promise<void>|undefined;
async function images(){
  if(!config.settings.Images){
    installing??=invoke('install_art').finally(()=>{installing=undefined;});
    try{await installing;artStatus='imagesReady';}catch{artStatus='imageFailure';}
  }else artStatus='imagesReady';
  artwork=indexArt(await invoke('art_files'));notify();
}
async function configure(value:any){
  await invoke('configure',{value});config=await invoke('config');
  if(typeof value.ShareReplays==='boolean')showSharingPrompt=false;
  if(value.Zoom)await invoke('zoom',{value:value.Zoom});
  if(SHARING_DEBUG&&'ShareReplays' in value)debug?.write('ShareReplays: '+config.settings.ShareReplays);
  if(value.ShareReplays===false)sharing.pause();
  notify();
}
const ready=(async()=>{
  config=await invoke('config');
  showSharingPrompt=config.showSharingPrompt;
  if(SHARING_DEBUG)debug?.write('ShareReplays: '+config.settings.ShareReplays);
  await native.event.listen('art-progress',({payload})=>{downloadMB=payload;artStatus=payload<0?'extractImages':'fetchImages';notify();});
  await native.webview.getCurrentWebview().onDragDropEvent(async({payload})=>{
    if(payload.type==='drop')await importFiles(payload.paths);
  });
  await invoke('zoom',{value:config.settings.Zoom});
  artwork=indexArt(await invoke('art_files'));void images().catch(console.error);
  void refresh().catch(console.error);setInterval(()=>void enqueueScan().catch(console.error),5000);
})();
window.addEventListener('keydown',e=>{
  if(!config||!(e.ctrlKey||e.metaKey)||!['+','=','-','0'].includes(e.key))return;
  e.preventDefault();const levels=[75,90,100,110,125,150,175,200];
  void configure({Zoom:e.key==='0'?100:levels[Math.max(0,Math.min(7,levels.indexOf(config.settings.Zoom)+(e.key==='-'?-1:1)))]});
});
export const journal={
  debug,
  async state(){await ready;return {...config,showSharingPrompt,games,replayLoading:loadingCount>0,keys:Object.keys(artwork.paths),editions:artwork.editions,artStatus,downloadMB,locale:navigator.language};},
  sharingPromptShown:()=>invoke('configure',{value:{SharingPromptShown:true}}),
  art:(key:string)=>native.core.convertFileSrc(artwork.paths[key]),
  changed(fn:ChangeListener){listeners.add(fn);return ()=>{listeners.delete(fn);};},
  async folder(){if(await invoke('choose_folder')){config=await invoke('config');await refresh();notify();}},
  files:()=>importFiles(null),
  settings:configure,refresh,link:(name:string)=>invoke('link',{name}),
  export:(uri:string,copy:boolean)=>invoke('export_image',{uri,copy})
};

