const base='https://oetkwidflirrastvqups.supabase.co/functions/v1/replays/';
const apikey='sb_publishable_TuICqpthWFZbt3EcPL2JXA_fVrgGaug';
const MIN_RETRY_SECONDS=30;
const CHALLENGE_NONCE_BYTES=32;
const MAX_REPLAY_MIB=8;
const MAX_GZIP_KIB=256;
const BYTES_PER_KIB=1024;
const MS_PER_SECOND=1000;
const b64=(data:ArrayBuffer)=>btoa(String.fromCharCode(...new Uint8Array(data)));
declare const SHARING_DEBUG:boolean;
const diagnostics=typeof SHARING_DEBUG==='undefined'||SHARING_DEBUG;
type Log=(message:string,id?:string)=>void;
// Display only. Account claims never control requests or authorization.
function sharingAccount(auth:any):string|undefined{
  const uuid=/^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i;
  const find=(data:any)=>[data?.accountId,data?.account_id,data?.account,data?.account?.id]
    .find(v=>typeof v==='string'&&uuid.test(v));
  const direct=find(auth);
  if(direct)return direct;
  const parts=typeof auth.token==='string'?auth.token.split('.'):[];
  if(parts.length!==3)return;
  try{
    const claims=JSON.parse(atob(parts[1].replace(/-/g,'+').replace(/_/g,'/')));
    return find(claims);
  }catch{return;}
}
export class ReplaySharing {
  private log?:Log;
  private lastScan?:string;
  private active?:AbortController;
  private done=new Set<string>();
  private key:(value?:string)=>Promise<string|null>;
  private send:typeof fetch;
  private retry:Storage;
  constructor(key:(value?:string)=>Promise<string|null>,retry:Storage,send=fetch,log?:Log){
    this.key=key;this.retry=retry;
    // WebView's fetch requires a Window receiver, even when stored on a client.
    this.send=send.bind(globalThis);
    if(diagnostics)this.log=log;
  }
  pause(){this.active?.abort();}
  async sync(files:Map<string,string>,read:(p:string)=>Promise<ArrayBuffer>){
    const pending=[...files].filter(([hash])=>!this.done.has(hash));
    if(diagnostics&&!this.active){
      const retryAt=Number(this.retry.getItem('retryAt'));
      const scan='Local files: '+files.size+', pending: '+pending.length+
        (retryAt>Date.now()?', retry at '+new Date(retryAt).toLocaleTimeString():'');
      if(this.lastScan!==scan)this.log?.(scan);
      this.lastScan=scan;
    }
    if(!pending.length||this.active||Number(this.retry.getItem('retryAt'))>Date.now())return;
    const control=this.active=new AbortController();
    let stage='key';
    const backoff=(seconds:number)=>{
      const delay=Math.max(MIN_RETRY_SECONDS,seconds||0);
      this.retry.setItem('retryAt',String(Date.now()+MS_PER_SECOND*delay));
      if(diagnostics)this.log?.('Retry in '+delay+'s');
    };
    const post=async(route:string,body:any,token?:string)=>{
      if(diagnostics)stage=route;
      const binary=body instanceof ArrayBuffer;
      const res=await this.send(base+route,{method:'POST',signal:control.signal,headers:{apikey,'Content-Type':binary?'application/octet-stream':'application/json',...(token?{Authorization:'Bearer '+token}:{})},body:binary?body:JSON.stringify(body)});
      if(diagnostics)this.log?.(route+' HTTP '+res.status+(res.ok?' OK':' failed'));
      if(!res.ok){backoff(Number(res.headers.get('Retry-After')));throw Error('Upload '+res.status);}return res;
    };
    try{
      const algorithm={name:'ECDSA',namedCurve:'P-256'};
      let saved=await this.key();
      if(!saved){const pair=await crypto.subtle.generateKey(algorithm,true,['sign','verify']);saved=await this.key(JSON.stringify(await crypto.subtle.exportKey('jwk',pair.privateKey)));}
      const jwk=JSON.parse(saved!);
      const privateKey=await crypto.subtle.importKey('jwk',jwk,algorithm,false,['sign']);
      const pub=await crypto.subtle.importKey('jwk',{kty:jwk.kty,crv:jwk.crv,x:jwk.x,y:jwk.y},algorithm,true,['verify']);
      const spki=b64(await crypto.subtle.exportKey('spki',pub));
      const {id,message}=await (await post('auth/challenge',{spki})).json();
      const msg=atob(message),prefix='furuyoni-replays-v1\n'+id+'\n';
      if(!msg.startsWith(prefix)||msg.length!==prefix.length+CHALLENGE_NONCE_BYTES)throw Error('Invalid challenge');
      const signature=b64(await crypto.subtle.sign({name:'ECDSA',hash:'SHA-256'},privateKey,Uint8Array.from(msg,c=>c.charCodeAt(0))));
      const auth=await (await post('auth/verify',{id,signature})).json();
      const {token}=auth;
      if(diagnostics){
        const account=sharingAccount(auth);
        this.log?.('Account ID: '+(account??'unavailable'),account);
      }
      for(const [index,[sha256,path]] of pending.entries()){
        if(diagnostics){stage='read/compress';this.log?.('Replay: '+sha256);}
        const bytes=await read(path);
        if(bytes.byteLength>MAX_REPLAY_MIB*BYTES_PER_KIB**2){if(diagnostics)this.log?.(`Skipped: over ${MAX_REPLAY_MIB} MiB`);this.done.add(sha256);continue;}
        const digest=await crypto.subtle.digest('SHA-256',bytes);
        if(Array.from(new Uint8Array(digest),n=>n.toString(16).padStart(2,'0')).join('').toUpperCase()!==sha256){
          if(diagnostics)this.log?.('Skipped: hash mismatch');
          continue;
        }
        const gzip=await new Response(new Blob([bytes]).stream().pipeThrough(new CompressionStream('gzip'))).arrayBuffer();
        if(gzip.byteLength>MAX_GZIP_KIB*BYTES_PER_KIB){if(diagnostics)this.log?.(`Skipped: compressed over ${MAX_GZIP_KIB} KiB`);this.done.add(sha256);continue;}
        const prep=await (await post('uploads/prepare',{files:[{sha256,originalSize:bytes.byteLength,gzipSize:gzip.byteLength}]},token)).json();
        if(prep.retrySeconds){backoff(prep.retrySeconds);break;}
        if(prep.duplicateHash?.toUpperCase()===sha256){
          // A stored replay marks the end of the newest-first upload batch.
          if(diagnostics)this.log?.('Duplicate: '+sha256+', skipped: '+(pending.length-index-1));
          for(const [hash] of pending)this.done.add(hash);
          break;
        }
        const ticket=prep.tickets?.[0];
        if(ticket?.sha256?.toUpperCase()!==sha256)throw Error('Unexpected ticket');
        await post('uploads/content',gzip,ticket.token);this.done.add(sha256);
      }
    }catch(error){
      if(diagnostics){
        const reason=error instanceof SyntaxError?'invalid JSON':
          error instanceof TypeError&&error.message.includes('Illegal invocation')?'Illegal invocation':
          error instanceof TypeError&&error.message.includes('Failed to fetch')?'Failed to fetch':
          error instanceof TypeError?'network or data error':
          error instanceof Error&&['Invalid challenge','Unexpected ticket'].includes(error.message)?error.message:'failed';
        this.log?.(control.signal.aborted?'Sync cancelled':stage+': '+reason);
      }
      if(!control.signal.aborted && Number(this.retry.getItem('retryAt'))<=Date.now())backoff(MIN_RETRY_SECONDS);
    }finally{
      this.active=undefined;
      if(diagnostics)this.log?.('Sync finished');
    }
  }
}

