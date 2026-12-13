// Wire values from Furuyoni.Constants. Only the subset used by this
// decoder is listed. Unknown actions and marks remain uncounted.
export const ActionType = {
  MoveCard: 1,
  MoveToken: 2,
  ShuffleDeck: 3,
  MarkAnimation: 5,
  ChangePhase: 11,
  UpdateAttack: 200,
  GenerateAttack: 201,
  GenerateAttackComplete: 202,
  EffectComplete: 204,
  DeclarePlayCard: 205,
  UpdateUsingCard: 206,
  RecordAssignDamage: 301,
  RecordCardEffect: 304,
  RecordGameEnd: 306,
} as const;

// ActionReason and DamageReason both use GameReason.
export const GameReason = {
  BasicAction: 2,
  BasicActionCost: 3,
  ShuffleDeck: 6,
  AttackDamage: 10000,
  ShuffleDeckDamage: 10003,
} as const;

export const UIMarkType = {Forward: 1, Back: 2, Aura: 3, Flare: 4, Breakaway: 5} as const;
export const CardZone = {
  Deck: 257,
  Hand: 258,
  Fold: 259,
  Special: 261,
  FieldUsing: 263,
} as const;
export type CardZone = typeof CardZone[keyof typeof CardZone];
export const TokenZone = {Life: 513, Aura: 514} as const;
export type TokenZone = typeof TokenZone[keyof typeof TokenZone];
export const TokenType = {Normal: 1} as const;

export const CardMainType = {Attack: 1, Enhance: 2, Action: 3} as const;
export const CardSubType = {None: 0, Reaction: 1, Throughout: 2} as const;

// Only this printing gets priority for Korean artwork. Version zero also
// accepts the numeric ID catalog, but does not identify a printing.
export const KOREAN_PRINTING_VERSION = 4117;
export function supportsNumericCardIds(version:unknown) {
  return version===0 || version===KOREAN_PRINTING_VERSION;
}
