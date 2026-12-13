import type {Game} from '../core/decode.ts';

import {baseGoddessId} from '../core/game-rules.ts';

const INITIAL_SCAN_BATCH_SIZE=5;

export type ReplayInventory=Record<string,{stamp:string,modified:number|null}>;

export function matchesFilters(game:Game,filters:number[]){
  return filters.every(f=>game.MyCandidates.split(',').some(x=>baseGoddessId(+x)===f));
}

export class ReplayLibrary {
  private cache=new Map<string,{stamp:string,game:Game}>();
  private previous?:Map<string,Game>;
  async scan(files:ReplayInventory,load:(path:string)=>Promise<Game>,onProgress?:(games:Game[])=>void){
    const cache=this.cache;
    const sources=new Map<string,string>();
    const matches=new Map<string,Game>();
    // Keep the existing list intact during refreshes and background polls.
    const publish=this.previous?undefined:onProgress;
    const entries=Object.entries(files);
    if(publish)entries.sort(([a,x],[b,y])=>(y.modified??-1)-(x.modified??-1)||a.localeCompare(b));
    let sorted:Game[]=[];
    const pending:Game[]=[];
    function flush(){
      if(!pending.length)return;
      sorted=sorted.concat(pending).sort((a,b)=>b.Time-a.Time||a.Hash.localeCompare(b.Hash));
      pending.length=0;
      publish?.(sorted);
    }
    for(const [path,{stamp}] of entries){
      try{
        if(cache.get(path)?.stamp!==stamp)cache.set(path,{stamp,game:await load(path)});
      }catch{cache.delete(path);continue;}
      const {game}=cache.get(path)!;
      if(!game.IsDraft||matches.has(game.Hash))continue;
      sources.set(game.Hash,path);
      matches.set(game.Hash,game);
      pending.push(game);
      if(publish&&pending.length===(sorted.length?INITIAL_SCAN_BATCH_SIZE:1))flush();
    }
    flush();
    for(const path of cache.keys())if(!(path in files))cache.delete(path);
    // The first scan establishes the baseline. Subsequent scans announce one new match at most.
    const previous=this.previous;
    const added=previous && sorted.find(game=>!previous.has(game.Hash));
    this.previous=matches;
    return {sorted,sources,added};
  }
}
