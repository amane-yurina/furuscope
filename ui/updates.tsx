import React,{useEffect,useState} from 'react';

type UpdateStatus='checking'|'upToDate'|'ready'|'checkFailed'|'installFailed'|'disabled'|'store';
const labels={
 ko:{
   check:'업데이트 확인',
   checking:'확인 및 다운로드 중…',
   upToDate:'최신 버전입니다',
   ready:'업데이트 준비 완료',
   install:'업데이트 후 재시작',
   later:'나중에',
   checkFailed:'업데이트를 확인할 수 없습니다',
   installFailed:'업데이트 실패 · 기존 버전을 사용 중입니다',
   download:'직접 다운로드',
   disabled:'자동 업데이트 미설정',
 },
 ja:{
   check:'更新を確認',
   checking:'確認・ダウンロード中…',
   upToDate:'最新です',
   ready:'更新の準備ができました',
   install:'更新して再起動',
   later:'後で',
   checkFailed:'更新を確認できません',
   installFailed:'更新失敗 · 旧バージョンを使用中',
   download:'手動ダウンロード',
   disabled:'自動更新は未設定です',
 },
 en:{
   check:'Check for updates',
   checking:'Checking and downloading…',
   upToDate:'Up to date',
   ready:'Update ready',
   install:'Restart to update',
   later:'Later',
   checkFailed:'Could not check for updates',
   installFailed:'Update failed · using previous version',
   download:'Download manually',
   disabled:'Automatic updates not configured',
 }
};
const invoke=window.__TAURI__.core.invoke;
const storeLabel={ko:'Microsoft Store에서 업데이트를 관리합니다',ja:'更新は Microsoft Store が管理します',en:'Updates are managed by Microsoft Store'};
export function useUpdates(windows:boolean){
 const [version,setVersion]=useState(''),[next,setNext]=useState(''),[status,setStatus]=useState<UpdateStatus>('checking'),[hidden,hide]=useState(false);
 async function check(){
   setStatus('checking');hide(false);
   try{
     const v=await invoke('check_update');
     setNext(v||'');setStatus(v?'ready':'upToDate');
   }catch{setStatus('checkFailed');}
 }
 async function install(){
   setStatus('checking');
   try{await invoke('install_update');}catch{setStatus('installFailed');}
 }
 useEffect(()=>{
   if(windows)void invoke('update_info').then(info=>{
     if(!info)return;
     setVersion(info.version);
     if(info.store)setStatus('store');
     else if(info.failed)setStatus('installFailed');
     else if(info.enabled)void check();
     else setStatus('disabled');
   }).catch(()=>setStatus('checkFailed'));
 },[windows]);
 return (lang:keyof typeof labels,settings:boolean)=>{
   const showToast=status==='ready'||status==='installFailed';
   if(!version||(!settings&&(hidden||!showToast)))return null;
   const l=labels[lang];
   if(status==='store')return <div className="update-row"><b>Furuscope {version}</b> {storeLabel[lang]}</div>;
   return <div className={settings?'update-row':'update-toast'} role="status">
     {settings&&<b>Furuscope {version}</b>}
     <span>{status==='ready'?next+' ':''}{l[status]}</span>
     {status==='ready'&&<button onClick={install}>{l.install}</button>}
     {settings&&status!=='checking'&&status!=='disabled'&&<button onClick={check}>{l.check}</button>}
     {(status==='checkFailed'||status==='installFailed'||status==='disabled')&&<button onClick={()=>invoke('link',{name:'download'}).catch(()=>setStatus('checkFailed'))}>{l.download}</button>}
     {!settings&&<button onClick={()=>hide(true)}>{l.later}</button>}
   </div>;
 };
}
