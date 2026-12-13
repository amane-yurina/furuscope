export const DRAFT_CANDIDATE_COUNT = 3;
export const SELECTED_GODDESS_COUNT = 2;

// Replay player IDs are absolute. Statistics are indexed relative to the viewer.
export type PlayerId = 1 | 2;
export function opponentOf(player:PlayerId):PlayerId {
  return player===1 ? 2 : 1;
}
export const Side = {Local: 0, Opponent: 1} as const;
export type Side = typeof Side[keyof typeof Side];
export const SIDES = [Side.Local, Side.Opponent] as const;

// The last two digits identify the goddess across all Another forms.
const FORM_STRIDE = 100;
export const baseGoddessId = (id:number) => id % FORM_STRIDE;
export const anotherForm = (id:number) => Math.floor(id / FORM_STRIDE);
export const goddessId = (base:number, form:number) => base + form * FORM_STRIDE;
