import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,mkdir,copyFile,writeFile,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {once} from 'node:events';
import {fixture,encode} from './fixture.ts';
import korean from '../data/card-artwork-ko.json' with {type:'json'};
import faces from '../data/faces.json' with {type:'json'};

const root=await mkdtemp(join(tmpdir(),'furuscope-native-'));
const folder=join(root,'fixtures');
const isWindows=process.platform==='win32';
await mkdir(folder);
for(const key of Object.keys(faces)){
  await copyFile('assets/Sakura.png',join(folder,'portrait_'+key+'.png'));
}
const koreanCache=process.argv[3];
if(koreanCache){
  const dir=join(root,'artwork','ko');
  await mkdir(dir,{recursive:true});
  for(const [code,source] of Object.entries(korean.cards)){
    await copyFile(join(koreanCache,source.replaceAll('/','_')+'.webp'),join(dir,code+'.webp'));
  }
  await mkdir(join(root,'commons-cards'));
}
await copyFile('assets/Sakura.png',join(koreanCache?join(root,'commons-cards'):folder,'na_01_yurina_o_n_1.png'));
await writeFile(join(root,'folder.txt'),folder);
await writeFile(join(root,'settings.json'),JSON.stringify({Language:koreanCache?'ko':'en',Images:folder,ShareReplays:false}));
await writeFile(join(folder,'sample.reply'),encode({...fixture,MatchSetting:{Version:4117}}));
const env={...process.env,FURUSCOPE_DATA:root};
if(isWindows)env.WEBVIEW2_USER_DATA_FOLDER=join(root,'webview2');
const app=spawn(resolve(process.argv[2]),['--native-smoke'],{env,stdio:'inherit'});
let timedOut=false;
const timeout=setTimeout(()=>{timedOut=true;app.kill();},90_000);
try {
  const [code,signal]=await once(app,'exit');
  assert.ok(!timedOut,'Timed out waiting for fixture deck and clipboard export');
  assert.equal(code,0,'Smoke process exited with '+(code??signal));
  assert.equal(await readFile(join(root,'smoke-result'),'utf8'),'passed');
} finally {
  clearTimeout(timeout);
  await rm(root,{recursive:true,force:true,maxRetries:5,retryDelay:500});
}
