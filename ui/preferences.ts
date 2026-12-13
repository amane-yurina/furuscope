import levels from '../data/zoom-levels.json' with {type:'json'};

export const ZOOM_LEVELS:readonly number[] = levels;
const DEFAULT_ZOOM_PERCENT = 100;

export function zoomForKey(current:number,key:string) {
  if(key==='0')return DEFAULT_ZOOM_PERCENT;
  const next=ZOOM_LEVELS.indexOf(current)+(key==='-'?-1:1);
  return ZOOM_LEVELS[Math.max(0,Math.min(ZOOM_LEVELS.length-1,next))];
}
