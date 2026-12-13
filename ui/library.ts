import type {Game} from '../core/decode.ts';

export function matchesFilters(game:Game,filters:number[]){
  return filters.every(f=>game.MyCandidates.split(',').some(x=>+x%100===f));
}

export class ReplayLibrary {
  private cache=new Map<string,{stamp:string,game:Game}>();
  private previous?:Map<string,Game>;
  async scan(files:Record<string,string>,load:(path:string)=>Promise<Game>){
    const cache=this.cache;
    const sources=new Map<string,string>();
    const matches=new Map<string,Game>();
    for(const [path,stamp] of Object.entries(files)){
      try{
        if(cache.get(path)?.stamp!==stamp)cache.set(path,{stamp,game:await load(path)});
        const {game}=cache.get(path)!;
        if(game.IsDraft){sources.set(game.Hash,path);matches.set(game.Hash,game);}
      }catch{cache.delete(path);}
    }
    for(const path of cache.keys())if(!(path in files))cache.delete(path);
    const sorted=[...matches.values()].sort((a,b)=>b.Time-a.Time||a.Hash.localeCompare(b.Hash));
    // The first scan establishes the baseline. Subsequent scans announce one new match at most.
    const previous=this.previous;
    const added=previous && sorted.find(game=>!previous.has(game.Hash));
    this.previous=matches;
    return {sorted,sources,added};
  }
}
