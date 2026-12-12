import React,{useEffect,useState} from 'react';

const labels={
 ko:['업데이트 확인','확인 및 다운로드 중…','최신 버전입니다','업데이트 준비 완료','업데이트 후 재시작','나중에','업데이트를 확인할 수 없습니다','업데이트 실패 · 기존 버전을 사용 중입니다','직접 다운로드','자동 업데이트 미설정'],
 ja:['更新を確認','確認・ダウンロード中…','最新です','更新の準備ができました','更新して再起動','後で','更新を確認できません','更新失敗 · 旧バージョンを使用中','手動ダウンロード','自動更新は未設定です'],
 en:['Check for updates','Checking and downloading…','Up to date','Update ready','Restart to update','Later','Could not check for updates','Update failed · using previous version','Download manually','Automatic updates not configured']
};
const invoke=window.__TAURI__.core.invoke;
const storeLabel={ko:'Microsoft Store에서 업데이트를 관리합니다',ja:'更新は Microsoft Store が管理します',en:'Updates are managed by Microsoft Store'};
export function useUpdates(windows:boolean){
 const [version,setVersion]=useState(''),[next,setNext]=useState(''),[status,setStatus]=useState(1),[hidden,hide]=useState(false);
 async function check(){
   setStatus(1);hide(false);
   try{
     const v=await invoke('check_update');
     setNext(v||'');setStatus(v?3:2);
   }catch{setStatus(6);}
 }
 async function install(){
   setStatus(1);
   try{await invoke('install_update');}catch{setStatus(7);}
 }
 useEffect(()=>{
   if(windows)void invoke('update_info').then(info=>{
     if(!info)return;
     setVersion(info.version);
     if(info.store)setStatus(10);
     else if(info.failed)setStatus(7);
     else if(info.enabled)void check();
     else setStatus(9);
   }).catch(()=>setStatus(6));
 },[windows]);
 return (lang:keyof typeof labels,settings:boolean)=>{
   if(!version||(!settings&&(hidden||![3,7].includes(status))))return null;
   const l=labels[lang];
   if(status===10)return <div className="update-row"><b>Furuscope {version}</b> {storeLabel[lang]}</div>;
   return <div className={settings?'update-row':'update-toast'} role="status">
     {settings&&<b>Furuscope {version}</b>}
     <span>{status===3?next+' ':''}{l[status]}</span>
     {status===3&&<button onClick={install}>{l[4]}</button>}
     {settings&&![1,9].includes(status)&&<button onClick={check}>{l[0]}</button>}
     {[6,7,9].includes(status)&&<button onClick={()=>invoke('link',{name:'download'}).catch(()=>setStatus(6))}>{l[8]}</button>}
     {!settings&&<button onClick={()=>hide(true)}>{l[5]}</button>}
   </div>;
 };
}
