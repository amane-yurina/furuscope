import test from 'node:test';
import assert from 'node:assert/strict';
import {ActionType,CardZone,TokenZone,TokenType,GameReason,UIMarkType} from '../core/replay-codes.ts';
import {zoomForKey,ZOOM_LEVELS} from '../ui/preferences.ts';
import {candidateNames,cardName,deckRows,overlayKeys,revealedNames} from '../ui/overlay-cards.ts';
import {analyze} from '../core/replay.ts';
import {unpack} from '../core/msgpack.ts';
import {fixture,encode} from './fixture.ts';
import {ReplayLibrary,matchesFilters} from '../ui/library.ts';
import {mkdtemp,mkdir,writeFile,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';

test('opponent hand and deck show the maximum unrevealed count only in possible',()=>{
  const hand={size:1,guaranteed:[],possible:[],unknownMin:1,unknownMax:1};
  assert.deepEqual(candidateNames(hand,'possible','ko'),['미공개 (1)']);
  assert.deepEqual(candidateNames(hand,'guaranteed','ko'),['—']);
  const deck={...hand,size:3,possible:['A','A'],unknownMin:2,unknownMax:3};
  assert.deepEqual(candidateNames(deck,'possible','ko'),['A','미공개 (3)']);
  assert.deepEqual(candidateNames(deck,'possible','ja'),['A','未公開 (3)']);
  assert.deepEqual(candidateNames(deck,'possible','en'),['A','Unrevealed (3)']);
  const known={...hand,guaranteed:['B'],unknownMin:0,unknownMax:0};
  assert.deepEqual(candidateNames(known,'possible','ko'),['—']);
  assert.deepEqual(candidateNames(known,'guaranteed','ko'),['B']);
});
import {ReplaySharing} from '../ui/sharing.ts';
import {statistics} from '../core/statistics.ts';
import {bars,barSeries,filterGroups,groupedBars} from '../ui/metrics.ts';
import {gunzipSync} from 'node:zlib';
import {appLanguage,hasPortraits,indexArt,koreanCodes,overlayArtPath,resolveArt} from '../ui/art-index.ts';
import faces from '../data/faces.json' with {type:'json'};

test('portrait coverage includes custom and alternate forms independently of Korean cards',()=>{
  const paths=Object.keys(faces).map(key=>'portrait_'+key+'.png');
  const alternate='portrait_01_a1.png';
  const partial=paths.filter(path=>path!==alternate);
  assert.equal(hasPortraits(indexArt(['na_01_yurina_o_n_1.png'])),false);
  assert.equal(hasPortraits(indexArt(partial)),false);
  const base=indexArt(partial,['custom/'+alternate,'custom/portrait_01.png']);
  assert.ok(hasPortraits(base));
  for(const key of ['portrait_01','portrait_01_a1']){
    assert.equal(resolveArt(base,new Map(),'ko',null,key).path,'custom/'+key+'.png');
  }
});
import {KoreanArt} from '../ui/korean-art.ts';
import koArt from '../data/card-artwork-ko.json' with {type:'json'};
import {setImmediate as tick} from 'node:timers/promises';

test('overlay includes my cards in artwork requests without changing opponent cards',()=>{
  const keys=['na_01_yurina_o_n_4'];
  const special='na_01_yurina_o_s_1';
  assert.equal(overlayKeys(null),null);
  assert.deepEqual(overlayKeys({keys,initialDeck:null}),keys);
  assert.deepEqual(overlayKeys({keys,initialDeck:{
    normal:[{card:{id:1,key:keys[0]},visibility:'hidden',zone:'hand',deckStatus:'notInDeck'}],
    special:[{card:{id:47,key:special},visibility:'revealed',status:'unused'}],
  }}),[keys[0],special]);
  assert.deepEqual(keys,['na_01_yurina_o_n_4']);
  assert.equal(cardName(special,'en'),'Tsukikage Crush');
  assert.equal(cardName(special,'ko'),'달그림자 떨어지니');
  assert.equal(cardName(keys[0],'ja'),'居合');
});

test('deck rows keep the eye-off icon until a reveal is confirmed, regardless of dimming',()=>{
  assert.deepEqual(deckRows(null,'normal'),[]);
  for(const [visibility,revealed] of [['unknown',false],['hidden',false],['revealed',true]] as const){
    const card={key:'a',id:1};
    for(const deckStatus of ['inDeck','possible','notInDeck'] as const){
      const row={card,visibility,deckStatus,zone:'unknown' as const};
      const rows=deckRows({normal:[{...row,card:{id:2,key:'b'}},row],special:[]},'normal');
      assert.deepEqual(rows.map(r=>r.key),['a','b']);
      assert.deepEqual(rows[0],{key:'a',revealed,dim:deckStatus==='notInDeck'});
    }
    for(const status of ['used','unused','unknown'] as const){
      assert.deepEqual(deckRows({normal:[],special:[{card,visibility,status}]},'special'),
        [{key:'a',revealed,dim:status==='used'}]);
    }
  }
});

test('overlay lists unique revealed names in observation order within each group',()=>{
  const keys=['na_01_yurina_o_n_4','na_01_yurina_o_s_1','na_01_yurina_o_n_1',
    'na_01_yurina_o_n_4_s2','na_01_yurina_o_s_1','#99999'];
  const cards=revealedNames(keys,'ko');
  assert.deepEqual([...cards.normal],[['거합',keys[0]],['참',keys[2]]]);
  assert.deepEqual([...cards.special],[['달그림자 떨어지니',keys[1]]]);
  assert.deepEqual([...cards.other],[['#99999','#99999']]);
  assert.deepEqual([...revealedNames(keys,'en').special.keys()],['Tsukikage Crush']);
  assert.deepEqual([...revealedNames(keys,'ja').normal.keys()],['居合','斬']);
  assert.deepEqual(revealedNames([],'ko'),{normal:new Map(),special:new Map(),other:new Map()});
});

test('zoom shortcuts follow the settings list, stop at either end and reset to 100%',()=>{
  const levels=[75,90,100,110,125,150,175,200];
  assert.deepEqual(ZOOM_LEVELS,levels);
  for(const [i,value] of levels.entries()){
    assert.equal(zoomForKey(value,'-'),levels[i-1]??value);
    assert.equal(zoomForKey(value,'+'),levels[i+1]??value);
    assert.equal(zoomForKey(value,'0'),100);
  }
});

// Keep literal bytes and replay codes here so that a changed mapping fails independently.
test('MessagePack reads fixed and variable lengths and skips extension payloads',()=>{
  const read=(...bytes:number[])=>unpack(Uint8Array.from(bytes));
  assert.deepEqual(read(0x94,0x7f,0xe0,0xff,0xa1,65),[127,-32,-1,'A']);
  assert.equal(read(0x81,0xa1,65,0xcd,1,0).A,256);
  assert.deepEqual(read(0xdd,0,0,0,1,0xc4,2,1,2),[Uint8Array.of(1,2)]);
  assert.equal(read(0xdf,0,0,0,1,0xda,0,1,65,0xc3).A,true);
  assert.deepEqual(read(0x93,0xd5,1,0,0,0xc7,1,2,0,0xc2),[null,null,false]);
  assert.throws(()=>read(0xc7,1,2),/Truncated/);
  assert.throws(()=>read(...Array(101).fill(0x91),0xc0),/Invalid nesting/);
});

test('wire attack and effect codes attribute damage until the scope closes',()=>{
  const event=(ActionType:number,payload:object={},ActionReason=0)=>({
    Action:{ActionType,PlayerId:2,Group:7,Payload:[0,payload],ActionReason}
  });
  const attack={AttackId:1,SourceCardId:10,OwnerId:1};
  const loss=event(2,{TokenType:1,OriginZoneId:7,TargetZoneId:0,MoveCount:1},10000);
  for(const start of [200,201]){
    const result=statistics({LocalPlayerId:1,InitData:{
      AllCardsData:{10:'attack',20:'effect'},TokenZones:[{ID:7,PlayerId:2,Type:513}]
    },Records:[
      event(start,attack),event(301,{DamageReason:10000}),loss,
      event(304,{CardId:20,OwnerId:1}),loss,event(204,{EffectId:20}),loss,
      event(202,{AttackId:1}),loss,
      event(start,attack),event(11),loss,
      event(start,attack),event(306),loss
    ]},[],{});
    assert.deepEqual(result.cards,[[0,'attack',0,2,0,0],[0,'effect',0,1,0,0]]);
  }
});

test('only versions 0 and 4117 resolve numeric IDs for bot decks and declared cards',()=>{
  for(const Version of [0,4117,4120,null]){
    const supported=Version===0||Version===4117;
    const game=analyze(encode({...fixture,InitData:{...fixture.InitData,CardZones:[],AllCardsData:{}},
      MatchSetting:{Version,AiScript:true,BotCardList:[1,10]},
      Records:[205,206].map(ActionType=>({Action:{ActionType,Payload:[1,{CardId:42,UserId:1,CardDataId:1}]}}))
    }));
    assert.deepEqual(game.OtherNormal,supported?['na_00_hajimari_a_n_1']:[]);
    assert.deepEqual(game.OtherSpecial,supported?['na_00_hajimari_a_s_1']:[]);
    assert.deepEqual(game.Unclassified,supported?[]:['#1','#10']);
    assert.deepEqual(game.Cards,supported?[[0,'na_00_hajimari_a_n_1',0,0,1,0]]:[]);
    assert.deepEqual(game.Unidentified,supported?[]:[[0,'',0,0,1,0]]);
  }
});

test('art follows the app language and preserves replay versions',()=>{
  assert.equal(appLanguage('system','ko-KR'),'ko');
  assert.equal(appLanguage('system','ja-JP'),'ja');
  assert.equal(appLanguage('system','fr-FR'),'en');
  assert.equal(appLanguage('en','ko-KR'),'en');
  assert.equal(analyze(encode(fixture)).MatchVersion,null);
  for(const Version of [4117,0,3123]){
    assert.equal(analyze(encode({...fixture,MatchSetting:{Version}})).MatchVersion,Version);
  }
});

test('Korean sources keep patch directories, shared art, extras and the correct printing',()=>{
  assert.equal(koreanCodes.length,251);
  assert.equal(new Set(Object.values(koArt.cards)).size,251);
  assert.deepEqual(Object.keys(koArt.hashes),koreanCodes);
  assert.equal(koArt.cards.na_02_saine_tokoyo_a1_n_1,'02_saine_a1_n_1');
  assert.equal(koArt.cards.na_01_yurina_o_n_5_s9_2,'01_yurina_o_n_5');
  assert.equal(koArt.cards.re_01_yurina_a2_n_2_s1_2,'patches/re-s2-ko/yurina-a2-n-003');
  assert.equal(koArt.cards.na_13_utsuro_a1_s_1_ex4,'patches/re-s2-ko/utsuro-a1-ex-004');
});

test('custom and same-edition images precede alternate Korean and Japanese printings',()=>{
  const key='na_01_yurina_o_n_1',ja=key+'.png',custom='custom/'+ja;
  const ko=new Map([[key,'slash.webp'],['re_01_yurina_o_n_2','flash.webp']]);
  const base=indexArt([ja]);
  assert.equal(resolveArt(indexArt([ja],[custom]),ko,'ko',4117,key).path,custom);
  assert.deepEqual(resolveArt(base,ko,'ko',4117,key),{path:'slash.webp',edition:undefined});
  for(const lang of ['en','ja'])assert.equal(resolveArt(base,ko,lang,4117,key).path,ja);
  for(const version of [null,0,4120]){
    assert.equal(resolveArt(base,ko,'ko',version,key).path,ja);
    assert.ok(resolveArt(indexArt([]),ko,'ko',version,key).edition);
  }
  const old='na_01_yurina_o_n_2',newer='re_01_yurina_o_n_2';
  assert.equal(resolveArt(indexArt([old+'.png']),ko,'ko',4117,old).path,old+'.png');
  const alternate=indexArt([newer+'.png']);
  assert.deepEqual(resolveArt(alternate,ko,'ko',4117,old),{path:'flash.webp',edition:newer});
  assert.equal(resolveArt(alternate,new Map(),'ko',4117,old).path,newer+'.png');
  assert.equal(resolveArt(base,ko,'ko',4117,'na_01_yurina_o_n_5').path,undefined);
});

test('overlay uses the app language for both names and live artwork',()=>{
  const key='na_01_yurina_o_n_1',ja=key+'.png',custom='custom/'+ja;
  const base=indexArt([ja]),ko=new Map([[key,'slash.webp'],['re_01_yurina_o_n_2','flash.webp']]);
  for(const [setting,name,path] of [['system','참','slash.webp'],['ja','斬',ja],['en','Slash',ja],['ko','참','slash.webp']]){
    const lang=appLanguage(setting,'ko-KR');
    assert.equal(revealedNames([key],lang).normal.get(name),key);
    assert.equal(overlayArtPath(base,ko,lang,key),path);
  }
  assert.equal(overlayArtPath(base,new Map(),'ko',key),ja);
  assert.equal(overlayArtPath(indexArt([ja],[custom]),ko,'ko',key),custom);
  assert.equal(overlayArtPath(base,ko,'ko','na_01_yurina_o_n_2'),'flash.webp');
});

test('Korean downloads prioritize the selected game, pause on language change and reuse cache',async()=>{
  const pending=new Map<string,(path:string)=>void>(),started:string[]=[];
  const [a,b,c,d]=koreanCodes;
  const queue=new KoreanArt(async()=>Object.fromEntries(koreanCodes.slice(4).map(k=>[k,k])),
    key=>new Promise(resolve=>{started.push(key);pending.set(key,resolve);}),()=>{});
  await queue.select(false,[]);
  assert.deepEqual(started,[]);
  await queue.select(true,[d,d,c]);
  assert.deepEqual(started,[d,c]);
  await queue.select(false,[]);
  pending.get(c)!('c.webp');
  await tick();
  assert.deepEqual(started,[d,c]);
  await queue.select(true,[b]);
  assert.deepEqual(started,[d,c,b]);
  pending.get(d)!('d.webp');
  await tick();
  assert.deepEqual(started,[d,c,b,a]);
  pending.get(b)!('b.webp');pending.get(a)!('a.webp');
  await tick();
  assert.equal(queue.files.size,251);
  assert.equal(queue.status,undefined);
  await queue.select(true,[]);
  assert.equal(started.length,4);
});

test('offline startup retains verified Korean images and stops the remaining requests',async()=>{
  let attempts=0;
  const queue=new KoreanArt(async()=>({[koreanCodes[0]]:'cached.webp'}),
    async()=>{attempts++;throw 'offline';},()=>{});
  await queue.select(true,[]);
  await tick();
  assert.equal(queue.files.get(koreanCodes[0]),'cached.webp');
  assert.equal(attempts,2);
  assert.equal(queue.status,'imageFailure');
});

test('draft selection, opening player, turn and identified committed play',()=>{
  const game=analyze(encode(fixture));
  assert.equal(game.IsDraft,true);
  assert.equal(game.WentFirst,false);
  assert.equal(game.FinalTurn,12);
  assert.equal(game.Cycle,1);
  assert.deepEqual(game.Rebuilds,[0,0]);
  assert.deepEqual(game.Normal,['na_01_yurina_o_n_1']);
  assert.deepEqual(game.Cards,[[0,'na_01_yurina_o_n_1',0,0,1,0]]);
});
test('rejects truncated and trailing bytes',()=>{
  assert.throws(()=>unpack(encode(fixture).subarray(0,-1)));
  assert.throws(()=>unpack(Buffer.from([1,2])));
});
test('non-draft replay stays outside the library',()=>{
  assert.equal(analyze(encode({...fixture,CharaIds:[1,2]})).IsDraft,false);
});
test('response suspension, net damage, and private basic-action cover',()=>{
  const actions:any[]=[];
  function action(type:number,payload:any={},group=0,reason=0){
    actions.push({Index:actions.length,Action:{ActionType:type,Payload:[1,payload],Group:group,ActionReason:reason}});
  }
  const move=(from:number,to:number,count:number)=>action(ActionType.MoveToken,{OriginZoneId:from,TargetZoneId:to,MoveCount:count,TokenType:TokenType.Normal});
  action(ActionType.UpdateUsingCard,{CardId:10,UserId:1});move(2,0,3);move(0,2,1);move(3,0,1);
  action(ActionType.DeclarePlayCard,{CardId:20,UserId:2});move(3,0,1);action(ActionType.UpdateUsingCard,{CardId:20,UserId:2});move(1,0,2);
  action(ActionType.MoveCard,{OriginZoneId:6,TargetZoneId:5,CardIds:[20]});move(2,0,1);action(ActionType.ChangePhase);move(1,0,9);
  action(ActionType.MoveCard,{OriginZoneId:4,TargetZoneId:5,CardIds:[10,-1]},8,GameReason.BasicActionCost);action(ActionType.MarkAnimation,{},8);
  const zone=(ID:number,PlayerId:number,Type:number)=>({ID,PlayerId,Type});
  const result=statistics({LocalPlayerId:1,Records:actions,InitData:{
    AllCardsData:{10:'attack',20:'response'},TokenZones:[zone(1,1,TokenZone.Aura),zone(2,2,TokenZone.Aura),zone(3,2,TokenZone.Life)],
    CardZones:[zone(4,1,CardZone.Hand),zone(5,1,CardZone.Fold),zone(6,2,CardZone.FieldUsing)]}},[],{});
  assert.deepEqual(result.cards,[[0,'attack',3,1,1,1],[1,'response',2,0,1,0]]);
  assert.ok(result.events.some(e=>e.kind==='cover' && e.key===null));
  assert.deepEqual(result.unidentified,[[0,'',0,0,0,1]]);
});
test('basic actions use the actor of a matching move, regardless of record order',()=>{
  const marker=(Group:number,Type:number,PlayerId=-1)=>({Action:{Group,PlayerId,ActionType:ActionType.MarkAnimation,Payload:[21,{Type}]}});
  const move=(Group:number,PlayerId:number,token:number=TokenType.Normal)=>({Action:{Group,PlayerId,ActionType:ActionType.MoveToken,ActionReason:GameReason.BasicAction,
    Payload:[0,{OriginZoneId:1,TargetZoneId:2,TokenType:token,MoveCount:1}]}});
  const game=analyze(encode({...fixture,LocalPlayerId:2,Records:[
    move(1,2),marker(1,UIMarkType.Forward),marker(2,UIMarkType.Back),move(2,1),move(2,1),marker(3,UIMarkType.Aura,2),
    marker(4,UIMarkType.Flare),move(4,2,3),marker(5,5),move(5,2),marker(6,UIMarkType.Aura),
    move(7,1),marker(7,UIMarkType.Breakaway),marker(8,6),move(8,2)
  ]}));
  assert.deepEqual(game.BasicActions,[
    {advance:1,retreat:0,recover:1,focus:1,breakaway:1},
    {advance:0,retreat:1,recover:0,focus:0,breakaway:1}
  ]);
  assert.deepEqual(bars(game,0,'goddess','actionsStat'),[{value:4}]);
  assert.deepEqual(bars(game,1,'goddess','actionsStat'),[{value:2}]);
  assert.deepEqual(bars(game,0,'goddess','breakaway'),[{value:1}]);
  assert.deepEqual(bars(game,1,'goddess','retreat'),[{value:1}]);
});
test('damage bars combine original and Another cards, and keep totals per player',()=>{
  const game=analyze(encode(fixture));
  game.Mine='2,101';
  game.Cards=[
    [0,'na_01_yurina_o_n_1',1,2,1,0],
    [0,'na_01_yurina_a1_n_3',3,1,2,1],
    [0,'na_02_saine_o_n_1',0,2,1,0],
    [1,'na_04_tokoyo_o_n_1',1,0,1,0]
  ];
  game.Unidentified=[[0,'',0,0,0,3],[1,'',0,0,1,0]];
  assert.deepEqual(bars(game,0,'goddess','damageStat'),[{value:9},{goddess:2,value:2},{goddess:101,value:7}]);
  assert.deepEqual(bars(game,0,'goddess','lifeStat').map(b=>b.value),[5,2,3]);
  assert.deepEqual(bars(game,0,'goddess','auraStat').map(b=>b.value),[4,0,4]);
  assert.deepEqual(bars(game,1,'goddess','damageStat').map(b=>b.value),[1,1,0]);
  assert.deepEqual(bars(game,0,'goddess','coversStat'),[{value:4}]);
  assert.deepEqual(bars(game,1,'goddess','usesStat'),[{value:2}]);
  assert.deepEqual(bars(game,0,'card','coversStat'),[{card:'',value:3},{card:'na_01_yurina_a1_n_3',value:1}]);
  assert.deepEqual(bars(game,0,'card','damageStat').map(b=>b.value),[4,3,2]);
  assert.deepEqual(bars(game,1,'card','lifeStat'),[]);
});
test('goddess groups share one scale and reserve common actions for combined profiles',()=>{
  const game=analyze(encode(fixture));
  game.Cards=[[0,'na_01_yurina_o_n_1',3,2,1,0]];
  game.BasicActions[1].advance=8;
  const {sides,max}=groupedBars(game,'goddess',['damageStat','lifeStat','actionsStat']);
  assert.equal(max,8);
  assert.deepEqual(sides[0].map(row=>row.goddess),[undefined,1,2]);
  assert.deepEqual(sides[0].map(row=>row.values),[
    {damageStat:5,lifeStat:2,actionsStat:0},
    {damageStat:5,lifeStat:2},
    {damageStat:0,lifeStat:0}
  ]);
  assert.equal(sides[1][0].values.actionsStat,8);
  assert.deepEqual(groupedBars(game,'goddess',['usesStat','coversStat']).sides.map(rows=>rows.length),[1,1]);
  assert.deepEqual(groupedBars(game,'goddess',[]),{sides:[[],[]],max:1});
});
test('card groups rank by selected metrics in order and omit zero bars',()=>{
  const game=analyze(encode(fixture));
  game.Cards=[[0,'a',2,0,1,0],[0,'b',0,2,3,1],[0,'c',3,0,1,0],[0,'d',0,0,0,0],[1,'a',0,1,5,0]];
  game.Unidentified=[[0,'',0,0,0,2]];
  const {sides,max}=groupedBars(game,'card',['damageStat','usesStat','coversStat']);
  assert.equal(max,5);
  assert.deepEqual(sides[0].map(row=>row.card),['c','b','a','']);
  assert.deepEqual(sides[0][1].values,{damageStat:2,usesStat:3,coversStat:1});
  assert.deepEqual(sides[0][3].values,{coversStat:2});
  assert.deepEqual(sides[1].map(row=>row.values),[{damageStat:1,usesStat:5}]);
});
test('only breakdowns with a visible parent are light, and spacing follows metric groups',()=>{
  const row={values:{damageStat:7,lifeStat:3,auraStat:4,actionsStat:2,advance:2,usesStat:3,coversStat:1}};
  const series=barSeries(row,['damageStat','lifeStat','auraStat','actionsStat','advance','usesStat','coversStat']);
  assert.deepEqual(series.filter(b=>b.child).map(b=>b.key),['lifeStat','auraStat','advance']);
  assert.deepEqual(series.filter(b=>b.joined).map(b=>b.key),['lifeStat','auraStat','advance']);
  const standalone=barSeries({values:{lifeStat:3,auraStat:4,advance:2}},['lifeStat','auraStat','advance']);
  assert.ok(standalone.every(b=>!b.child));
  assert.deepEqual(standalone.map(b=>b.joined),[false,true,false]);
});
test('bar styling uses visible values on each card, including skipped metrics',()=>{
  const keys=['damageStat','lifeStat','auraStat','usesStat'] as const;
  assert.deepEqual(barSeries({values:{damageStat:4,auraStat:4}},[...keys]),[
    {key:'damageStat',value:4,joined:false,child:false},
    {key:'lifeStat',value:0,joined:true,child:true},
    {key:'auraStat',value:4,joined:true,child:true}
  ]);
  assert.deepEqual(barSeries({values:{lifeStat:2,usesStat:1}},[...keys]),[
    {key:'lifeStat',value:2,joined:false,child:false},
    {key:'usesStat',value:1,joined:false,child:false}
  ]);
});
test('selected damage breakdowns show zero only beside a visible card total',()=>{
  const game=analyze(encode(fixture));
  game.Cards=[[0,'life',0,4,1,0],[0,'aura',3,0,1,0],[0,'other',0,0,1,0]];
  const keys=['damageStat','lifeStat','auraStat','usesStat'] as const;
  const {sides,max}=groupedBars(game,'card',[...keys]);
  const [life,aura,other]=sides[0];
  assert.equal(max,4);
  assert.deepEqual(sides[0].map(row=>barSeries(row,[...keys]).map(b=>b.value)),[
    [4,4,0,1],[3,0,3,1],[1]
  ]);
  assert.deepEqual(barSeries(life,['damageStat','auraStat']).map(b=>b.value),[4,0]);
  assert.deepEqual(barSeries(aura,['damageStat','lifeStat']).map(b=>b.value),[3,0]);
  assert.deepEqual(barSeries(other,['damageStat','lifeStat','auraStat']),[]);
  assert.deepEqual(barSeries(life,['auraStat']),[]);
  assert.deepEqual(barSeries(aura,['lifeStat']),[]);
  assert.deepEqual(barSeries(life,['lifeStat']),[{key:'lifeStat',value:4,joined:false,child:false}]);
  assert.deepEqual(barSeries({values:{actionsStat:2}},['actionsStat','advance']).map(b=>b.value),[2]);
});
test('opt-in sharing client prepares and sends the matching compressed replay once',async()=>{
  const dir=await mkdtemp(join(tmpdir(),'sharing-test-'));
  try{
    const path=join(dir,'one.reply'),bytes=encode(fixture),hash=analyze(bytes).Hash;
    await writeFile(path,bytes);
    const calls:string[]=[];
    const id='00000000-0000-0000-0000-000000000001';
    const send=async(url:any,req:any)=>{
      const route=url.split('/').slice(-2).join('/');calls.push(route);
      if(route==='auth/challenge')return Response.json({id,message:Buffer.concat([Buffer.from('furuyoni-replays-v1\n'+id+'\n'),Buffer.alloc(32)]).toString('base64')});
      if(route==='auth/verify')return Response.json({token:'session',accountId:account});
      if(route==='uploads/prepare'){assert.equal(JSON.parse(req.body).files[0].sha256,hash);return Response.json({tickets:[{sha256:hash,token:'ticket'}]});}
      assert.deepEqual(gunzipSync(new Uint8Array(req.body)),bytes);return new Response('');
    };
    let jwk:string|null=null;
    const store=new Map();
    const account='00000000-0000-0000-0000-000000000002';
    const logs:string[]=[];
    let displayed:string|undefined;
    const storage={getItem:k=>store.get(k)??null,setItem:(k,v)=>store.set(k,v)};
    const makeClient=sender=>new ReplaySharing(async v=>jwk=v??jwk,storage,sender,(line,id)=>{
      logs.push(line);
      if(id)displayed=id;
    });
    const client=makeClient(function(this:unknown,url,req){
      if(this!==globalThis)throw new TypeError('Illegal invocation');
      return send(url,req);
    });
    const files=new Map([[hash,path]]);
    const read=async()=>Uint8Array.from(bytes).buffer;
    await client.sync(files,read);await client.sync(files,read);
    assert.deepEqual(calls,['auth/challenge','auth/verify','uploads/prepare','uploads/content']);
    assert.equal(displayed,account);
    assert.ok(logs.includes('uploads/content HTTP 200 OK'));
    for(const token of ['opaque','header.'+Buffer.from(JSON.stringify({account_id:account})).toString('base64url')+'.signature']){
      displayed=undefined;
      logs.length=0;
      const fallback=makeClient((url,req)=>url.endsWith('auth/verify')?Response.json({token}):send(url,req));
      await fallback.sync(files,read);
      assert.equal(displayed,token==='opaque'?undefined:account);
      assert.ok(!logs.join(' ').includes(token));
    }
    logs.length=0;
    const duplicate=makeClient((url,req)=>url.endsWith('prepare')?Response.json({duplicateHash:hash}):send(url,req));
    await duplicate.sync(new Map([...files,['older',path]]),read);
    assert.ok(logs.includes('Duplicate: '+hash+', skipped: 1'));
    assert.ok(!logs.some(line=>line.includes('uploads/content')));
    for(const reason of ['Illegal invocation','Failed to fetch']){
      store.clear();
      logs.length=0;
      const broken=makeClient(async()=>{throw new TypeError(reason);});
      await broken.sync(files,read);
      assert.ok(logs.includes('auth/challenge: '+reason));
    }
    for(const [route,status] of [['auth/verify',401],['uploads/content',500]] as const){
      store.clear();
      logs.length=0;
      const failing=makeClient((url,req)=>url.endsWith(route)?new Response('private error',{status}):send(url,req));
      await failing.sync(files,read);
      assert.ok(logs.includes(route+' HTTP '+status+' failed'));
      assert.ok(logs.includes('Retry in 30s'));
      assert.doesNotMatch(logs.join(' '),/session|ticket|private error/);
    }
  }finally{await rm(dir,{recursive:true,force:true});}
});
const replayFile=(modified:number|null)=>({stamp:String(modified),modified});

test('startup publishes the newest valid file first, then groups of five distinct drafts',async()=>{
  const lib=new ReplayLibrary();
  const base=analyze(encode(fixture));
  const files=Object.fromEntries(Array.from({length:13},(_,i)=>[String(i),replayFile(i)]));
  files.broken=replayFile(15);
  files.ignored=replayFile(14);
  files.copy=replayFile(11.5);
  const reads:string[]=[];
  const batches:(typeof base)[][]=[];
  const result=await lib.scan(files,async path=>{
    reads.push(path);
    if(path==='broken')throw Error('Incomplete');
    if(path==='ignored')return {...base,IsDraft:false};
    const id=path==='copy'?'12':path;
    return {...base,Hash:id,Time:base.Time-Number(id)};
  },games=>{
    if(!batches.length)assert.deepEqual(reads,['broken','ignored','12']);
    batches.push(games);
  });
  assert.deepEqual(batches.map(games=>games.length),[1,6,11,13]);
  assert.deepEqual(batches[0].map(g=>g.Hash),['12']);
  assert.deepEqual(batches[1].map(g=>g.Hash),['7','8','9','10','11','12']);
  assert.deepEqual(result.sorted,batches.at(-1));
  assert.equal(result.added,undefined);
  assert.equal(result.sources.size,13);
  delete files.broken;
  const nextReads:string[]=[];
  const next=await lib.scan({...files,new:replayFile(16)},async path=>{
    nextReads.push(path);
    return {...base,Hash:'new'};
  },()=>assert.fail('A rescan must not replace the list with partial results'));
  assert.deepEqual(nextReads,['new']);
  assert.equal(next.added?.Hash,'new');
});

test('startup flushes the last partial batch once, including small libraries',async()=>{
  const base=analyze(encode(fixture));
  for(const expected of [[],[1],[1,5],[1,6]]){
    const count=expected.at(-1)??0;
    const files=Object.fromEntries(Array.from({length:count},(_,i)=>[String(i),replayFile(i)]));
    const batches:number[]=[];
    const result=await new ReplayLibrary().scan(files,async Hash=>({...base,Hash}),games=>batches.push(games.length));
    assert.deepEqual(batches,expected);
    assert.equal(result.sorted.length,count);
  }
});

test('library worker recovers incomplete replays and deduplicates imports',async()=>{
  const lib=new ReplayLibrary();
  const game=analyze(encode(fixture));
  const incomplete=await lib.scan({watched:replayFile(0)},async()=>{throw Error('Incomplete');});
  assert.deepEqual(incomplete.sorted,[]);
  assert.equal(incomplete.added,undefined);
  const complete=await lib.scan({watched:replayFile(1),imported:replayFile(2)},async()=>game);
  assert.deepEqual(complete.sorted,[game]);
  assert.equal(complete.added,game);
  const cached=await lib.scan({imported:replayFile(2)},async()=>{throw Error('Expected cached result');});
  assert.deepEqual(cached.sorted,[game]);
  assert.equal(cached.added,undefined);
});
test('scan announces only the newest newly added draft, once per change',async()=>{
  const lib=new ReplayLibrary();
  const base=analyze(encode(fixture));
  const recent={...base,Hash:'recent',Time:base.Time-1};
  const older={...base,Hash:'older',Time:base.Time-2};
  const byPath={base,older,recent,copy:base,ignored:{...base,Hash:'ignored',IsDraft:false}};
  const scan=(...paths:(keyof typeof byPath)[])=>lib.scan(
    Object.fromEntries(paths.map(p=>[p,replayFile(1)])),async p=>byPath[p as keyof typeof byPath]);
  assert.equal((await scan('base')).added,undefined);
  assert.equal((await scan('base','copy','ignored')).added,undefined);
  const batch=await scan('base','older','recent');
  assert.deepEqual(batch.sorted,[base,recent,older]);
  assert.equal(batch.added,recent);
  assert.equal((await scan('base','recent','older')).added,undefined);
  assert.equal((await scan('base','older')).added,undefined);
  assert.equal((await lib.scan({base:replayFile(1),older:replayFile(2)},async()=>recent)).added,recent);
});
test('candidate filters match Another forms and require every selected goddess',()=>{
  const game={...analyze(encode(fixture)),MyCandidates:'3,101,205'};
  assert.equal(matchesFilters(game,[]),true);
  assert.equal(matchesFilters(game,[1,3,5]),true);
  assert.equal(matchesFilters(game,[1,2]),false);
});
test('opponent rebuilds and multiple return actions do not inflate local cycle',()=>{
  const rebuild=(id:number)=>[ActionType.MoveCard,ActionType.MoveCard,ActionType.ShuffleDeck].map(type=>({
    Action:{PlayerId:id,ActionType:type,Group:22,ActionReason:type===ActionType.MoveCard?GameReason.ShuffleDeck:0}
  }));
  const game=analyze(encode({...fixture,Records:[...fixture.Records,...rebuild(2),...rebuild(1)]}));
  assert.equal(game.Cycle,2);
  assert.deepEqual(game.Rebuilds,[1,1]);
});
test('rebuilds are independent per player and appear below covers only in goddess stats',()=>{
  const action=(PlayerId:number,Group:number,ActionType:number,ActionReason=0)=>({Action:{PlayerId,Group,ActionType,ActionReason}});
  const moveCard=(player:number,group:number)=>action(player,group,ActionType.MoveCard,GameReason.ShuffleDeck);
  const damage=(player:number,group:number)=>action(player,group,ActionType.MoveToken,GameReason.ShuffleDeckDamage);
  const shuffle=(player:number,group:number)=>action(player,group,ActionType.ShuffleDeck);
  const game=analyze(encode({...fixture,LocalPlayerId:2,Records:[...fixture.Records,
    moveCard(1,7),damage(2,7),shuffle(1,7),shuffle(2,7),shuffle(2,7),
    damage(1,8),moveCard(1,8),shuffle(1,8),
    moveCard(2,9),shuffle(1,9)
  ]}));
  assert.deepEqual(game.Rebuilds,[1,2]);
  assert.equal(game.Cycle,2);
  assert.deepEqual(filterGroups.goddess.at(-1),['usesStat','coversStat','rebuildsStat']);
  assert.deepEqual(filterGroups.card.at(-1),['usesStat','coversStat']);
  const {sides,max}=groupedBars(game,'goddess',['actionsStat','rebuildsStat']);
  assert.equal(max,2);
  assert.deepEqual(sides.map(rows=>rows.map(row=>row.values)),[
    [{actionsStat:0,rebuildsStat:1}],[{actionsStat:0,rebuildsStat:2}]
  ]);
});
