import titles from '../data/card-names.json' with {type:'json'};
import translations from '../data/strings.json' with {type:'json'};

type DeckCard = {
  card: {id:number, key:string};
  visibility:'hidden'|'revealed'|'unknown';
};

export type ZonePossibilities = {
  size:number;
  guaranteed:string[];
  possible:string[];
  unknownMin:number;
  unknownMax:number;
};

export type OverlayCards = {
  keys:string[];
  hand:ZonePossibilities|null;
  deck:ZonePossibilities|null;
  initialDeck:{
    normal:(DeckCard & {
      zone:'hand'|'deck'|'discard'|'covered'|'special'|'enhancement'|'playing'|'outside'|'unknown';
      deckStatus:'inDeck'|'possible'|'notInDeck';
    })[];
    special:(DeckCard & {status:'unused'|'used'|'unknown'})[];
  } | null;
};

type Deck=NonNullable<OverlayCards['initialDeck']>;
export function deckRows(deck:Deck|null,kind:keyof Deck){
  return [...(deck?.[kind]??[])].sort((a,b)=>a.card.id-b.card.id).map(row=>({
    key:row.card.key,
    revealed:row.visibility==='revealed',
    dim:'deckStatus' in row?row.deckStatus==='notInDeck':row.status==='used'
  }));
}

export function cardName(key:string,language:string){
  return titles[key]?.[['ko','ja','en'].indexOf(language)]||key;
}

export function candidateNames(zone:ZonePossibilities,kind:'guaranteed'|'possible',language:keyof typeof translations){
  const names=[...new Set(zone[kind].map(key=>cardName(key,language)))];
  if(kind==='possible' && zone.unknownMax>0){
    names.push(`${translations[language].unrevealed} (${zone.unknownMax})`);
  }
  return names.length?names:['—'];
}

export function overlayKeys(cards:Pick<OverlayCards,'keys'|'initialDeck'>|null){
  if(!cards)return null;
  const {keys,initialDeck}=cards;
  if(!initialDeck)return keys;
  const mine=[...initialDeck.normal,...initialDeck.special].map(row=>row.card.key);
  return [...new Set([...keys,...mine])];
}

export function revealedNames(keys:string[],language:string){
  const groups={normal:new Map<string,string>(),special:new Map<string,string>(),other:new Map<string,string>()};
  for(const key of keys){
    const kind=key.includes('_n_')?'normal':key.includes('_s_')?'special':'other';
    const name=cardName(key,language);
    if(!groups[kind].has(name))groups[kind].set(name,key);
  }
  return groups;
}
