import {KOREAN_PRINTING_VERSION} from '../core/replay-codes.ts';
import names from '../data/card-names.json' with {type:'json'};
import korean from '../data/card-artwork-ko.json' with {type:'json'};
import faces from '../data/faces.json' with {type:'json'};

export function hasPortraits(base:ReturnType<typeof indexArt>){
  return Object.keys(faces).every(key=>base.paths['portrait_'+key]);
}

const catalog=names as Record<string,string[]>;
const uniqueTitles=new Map<string,string|null>();
for(const [key,labels] of Object.entries(catalog)){
  for(const title of new Set(labels.filter(Boolean).map(s=>s.normalize('NFKC').toLowerCase()))){
    uniqueTitles.set(title,uniqueTitles.has(title)?null:key);
  }
}
const slots=(k:string)=>k.slice(3).replace(/_s\d+(?:_\d+)?$/,'');
const keyFor=(path:string)=>{
  const stem=path.split(/[\\/]/).pop()!.replace(/\.[^.]+$/,'').normalize('NFKC').toLowerCase().replace(/[.-]/g,'_');
  if(stem==='na_01_yurina_o_n_5_s9_5')return 'na_01_yurina_o_n_5_s9_2';
  return uniqueTitles.get(path.split(/[\\/]/).pop()!.replace(/\.[^.]+$/,'').normalize('NFKC').toLowerCase())??stem;
};
export function indexArt(paths:string[],custom:string[]=[]){
    const overrides=new Map(custom.map(path=>[keyFor(path),path]));
    const found=new Map(paths.map(path=>[keyFor(path),path]));
    for(const [key,path] of overrides)found.set(key,path);
    const editions=new Map<string,string>(), originals=new Set(found.keys());
    for(const [key,title] of Object.entries(catalog)){
      if(found.has(key)||!title[1])continue;
      const candidates=[...originals].filter(k=>catalog[k]?.[0]===title[0]&&catalog[k]?.[1]===title[1]&&
        (slots(k)===slots(key)||(k.slice(0,2)!==key.slice(0,2)&&slots(k).replace(/_\d+$/,'')===slots(key).replace(/_\d+$/,''))));
      const source=candidates.sort((a,b)=>Number(slots(b)===slots(key))-Number(slots(a)===slots(key)) ||
        Number(b.slice(0,2)===key.slice(0,2))-Number(a.slice(0,2)===key.slice(0,2)) || a.length-b.length || a.localeCompare(b))[0];
      if(source){found.set(key,found.get(source)!);editions.set(key,source);}
    }
    return {paths:Object.fromEntries(found),editions:Object.fromEntries(editions),overrides};
}

export const koreanCodes=Object.keys(korean.cards);
// Limit translated alternatives to the same printed slot and both catalog names.
const alternatives=new Map<string,string>();
for(const [key,[ko,ja]] of Object.entries(catalog)){
  if(!ko||!ja||Object.hasOwn(korean.cards,key))continue;
  const matches=koreanCodes.filter(k=>slots(k)===slots(key)&&catalog[k][0]===ko&&catalog[k][1]===ja);
  if(matches.length===1)alternatives.set(key,matches[0]);
}

export function appLanguage(setting:string,locale:string){
  const lang=setting==='system'?locale.split('-')[0].toLowerCase():setting;
  return lang==='ko'||lang==='ja'?lang:'en';
}

export function resolveArt(base:ReturnType<typeof indexArt>,translated:Map<string,string>,lang:string,version:number|null,key:string){
  const path=base.paths[key],edition=base.editions[key];
  if(lang!=='ko'||base.overrides.has(key))return {path,edition};
  const exact=translated.get(key);
  if(version===KOREAN_PRINTING_VERSION&&exact)return {path:exact,edition:undefined};
  if(path&&!edition)return {path,edition};
  // A replay code can refer to both Shinmaku and Reprint. Never infer the
  // printing from the code prefix or treat an unknown version as 4117.
  const other=alternatives.get(key);
  if(other&&translated.has(other))return {path:translated.get(other),edition:other};
  if(exact)return {path:exact,edition:korean.season+' · '+key};
  return {path,edition};
}

export function koreanPriority(keys:string[]){
  return keys.map(key=>alternatives.get(key)??key);
}

// Live games have no replay version. Prefer the localized image for the
// same card or its matching title and slot, without assuming a replay printing.
export function overlayArtPath(base:ReturnType<typeof indexArt>,translated:Map<string,string>,lang:string,key:string){
  if(lang==='ko'&&!base.overrides.has(key)){
    const localized=translated.get(alternatives.get(key)??key);
    if(localized)return localized;
  }
  return base.paths[key];
}
