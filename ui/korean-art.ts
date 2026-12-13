import {koreanCodes,koreanPriority} from './art-index.ts';

const MAX_CONCURRENT_DOWNLOADS=2;

// One queue per app session. Language and selection changes only affect pending work.
export class KoreanArt {
  readonly files=new Map<string,string>();
  private waiting=new Set(koreanCodes);
  private started=false;
  private enabled=false;
  private active=0;
  private stopped=false;
  private load:()=>Promise<Record<string,string>>;
  private download:(key:string)=>Promise<string>;
  private notify:()=>void;

  constructor(load:()=>Promise<Record<string,string>>,download:(key:string)=>Promise<string>,notify:()=>void){
    this.load=load;
    this.download=download;
    this.notify=notify;
  }

  get status(){
    if(!this.enabled||this.files.size===koreanCodes.length)return;
    return this.stopped||(!this.active&&!this.waiting.size)?'imageFailure':'fetchKorean';
  }

  async select(enabled:boolean,keys:string[]){
    this.enabled=enabled;
    if(!enabled)return;
    const first=koreanPriority(keys).filter(key=>this.waiting.has(key));
    this.waiting=new Set([...first,...this.waiting]);
    if(!this.started){
      this.started=true;
      this.notify();
      try{
        for(const [key,path] of Object.entries(await this.load())){
          if(this.waiting.delete(key))this.files.set(key,path);
        }
      }catch(e){this.stopped=true;console.error(e);}
      this.ready=true;
      this.notify();
    }
    this.pump();
  }

  private ready=false;
  private pump(){
    while(this.ready&&this.enabled&&!this.stopped&&this.active<MAX_CONCURRENT_DOWNLOADS&&this.waiting.size){
      const key=this.waiting.values().next().value!;
      this.waiting.delete(key);
      this.active++;
      void this.download(key).then(path=>{this.files.set(key,path);},error=>{
        if(error==='offline')this.stopped=true;
        console.warn('Korean artwork',key,error);
      }).finally(()=>{
        this.active--;
        this.pump();
        this.notify();
      });
    }
  }
}
