// Run after web/scripts/sync-card-images.mjs. Normal app builds need no sibling checkout.
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
import names from '../data/card-names.json' with {type:'json'};

const web=process.argv[2]??'../furuyoni-server/web';
const resources=join(web,'src/main/resources'),cache=join(web,'target/yonicodex');
const season='re-1-2';
const localized=JSON.parse(readFileSync(join(resources,'data/card-image-locales.json'),'utf8')).ko[season];
const sources=new Map();
for(const line of readFileSync(join(cache,'audit.csv'),'utf8').trim().split(/\r?\n/).slice(1)){
  // The name field can contain commas and escaped quotes.
  const match=/^"([^"]+)","(\w+)","(?:[^"]|"")*","[^"]+","((?:patches\/re-s2-ko\/)?[\w-]+)","(ok|shared)"$/.exec(line);
  if(!match)throw Error('Invalid audit row: '+line);
  const [,form,code,source]=match;
  if(code==='na_02_saine_tokoyo_a1_n_1'&&form!=='saine-a1')continue;
  if(!names[code]||!localized[code]||(sources.has(code)&&sources.get(code)!==source))throw Error(code);
  sources.set(code,source);
}
const cards={},hashes={};
for(const code of Object.keys(localized).sort()){
  const source=sources.get(code);
  if(!source)throw Error('No source for '+code);
  const data=readFileSync(join(cache,source.replaceAll('/','_')+'.webp'));
  const published=readFileSync(join(resources,'static/assets/cards/ko',localized[code]+'.webp'));
  if(!data.equals(published)||data.toString('ascii',8,12)!=='WEBP')throw Error('Image mismatch: '+code);
  cards[code]=source;
  hashes[code]=createHash('sha256').update(data).digest('hex');
}
if(sources.size!==251)throw Error('Review the new Korean card count: '+sources.size);
writeFileSync(new URL('../data/card-artwork-ko.json',import.meta.url),JSON.stringify({version:1,season,cards,hashes},null,2)+'\n');
console.log('Verified',sources.size,'Korean card images');
