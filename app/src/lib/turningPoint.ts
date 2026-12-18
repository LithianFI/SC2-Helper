// "What decided this game" in a sentence, from the game's turning point, macro first: what the side
// that fell behind did (supply blocks, idle production, a bank) before what it lacked (workers, bases).
import type { Fight, GameDetail, TurnArmy, TurnMacro, TurningPoint } from "./api";
import { gameTime } from "./format";

/** A bank this much larger than the other side's, when the game turned, is a fact worth telling. */
const BANK_GAP = 500;
/** An income this much higher (as a share) is a fact worth telling. */
const INCOME_GAP = 0.1;
/** Supply blocked this long within the turn's window. */
const SUPPLY_BLOCK_SECONDS = 10;
/** Town halls idle this share of the window. Lower fired in most games, wins included: around
 * fights production pauses on both sides. */
const PRODUCTION_IDLE_SHARE = 0.5;
/** Why a bank built up, from the share of army production idle while the side could spend. Banks
 * past the gap split into these two groups (in pro games and your own): production that wasn't
 * used, or production that was busy and still too little for the income. In between says neither. */
const BANK_IDLE_SHARE = 0.6;
const BANK_BUSY_SHARE = 0.3;
const WORKER_GAP = 8;
/** Army supplies this far apart (as a share of the larger) make a fight one-sided before it starts. */
const ARMY_SUPPLY_GAP = 0.15;
/** Macro facts on the card; the game page lists them all. */
const CARD_FACTS = 2;

export interface TurnSummary {
  /** "Fell behind for good at 7:30" / "Ahead from the opening". */
  headline: string;
  /** For the card: the fight, or the most telling macro facts. */
  reason: string;
  /** For the game page: the deciding fight in full (with what killed most), if a fight decided it. */
  fight: string | null;
  /** Every macro fact found, most telling first, for the game page. */
  facts: string[];
  /** "−1,612 by 7:44", the lead in resources invested once it was decided. */
  lead: string;
  isWin: boolean;
}

/** Who fell behind at the turn, and how to name both sides in a sentence. */
interface Sides {
  loser: TurnMacro;
  winner: TurnMacro;
  /** "you were" / "your opponent was". */
  loserWas: string;
  /** "your" / "your opponent's". */
  loserPossessive: string;
  loserIsOwn: boolean;
}

const count = (value: number) => Math.round(value).toLocaleString("en-US");
const signed = (value: number) => `${value < 0 ? "−" : "+"}${count(Math.abs(value))}`;

/** Null without a turning point (team games, close games, ties). */
export function turnSummary(detail: GameDetail): TurnSummary | null {
  const turn = detail.turningPoint;
  if (turn === null) return null;
  const isWin = turn.lead > 0;
  const sides: Sides = isWin
    ? {
        loser: turn.enemy,
        winner: turn.own,
        loserWas: "your opponent was",
        loserPossessive: "your opponent's",
        loserIsOwn: false,
      }
    : { loser: turn.own, winner: turn.enemy, loserWas: "you were", loserPossessive: "your", loserIsOwn: true };
  const facts = macroFacts(turn, sides);
  const fight = turn.fightIndex === null ? null : (detail.army.fights[turn.fightIndex] ?? null);
  const macroReason = facts.slice(0, CARD_FACTS).join("; ") || outBuilt(isWin);
  return {
    headline: headline(turn, isWin),
    reason:
      fight !== null ? [fightReason(fight, turn, isWin, false), ...facts.slice(0, 1)].join("; ") : macroReason,
    fight: fight !== null ? fightReason(fight, turn, isWin, true) : null,
    facts,
    lead: `${signed(turn.lead)} by ${gameTime(turn.decidedSeconds)}`,
    isWin,
  };
}

function headline(turn: TurningPoint, isWin: boolean): string {
  if (turn.isEarly) return isWin ? "Ahead from the opening" : "Behind from the opening";
  return `${isWin ? "Took the lead" : "Fell behind"} for good at ${gameTime(turn.atSeconds)}`;
}

function outBuilt(isWin: boolean): string {
  return isWin ? "you out-built your opponent without a fight" : "your opponent out-built you without a fight";
}

/** Most telling first: what the side that fell behind did, then what it lacked. */
function macroFacts(turn: TurningPoint, sides: Sides): string[] {
  const { loser, winner, loserWas, loserPossessive, loserIsOwn } = sides;
  const facts: string[] = [];
  if (loser.supplyBlockedSeconds >= SUPPLY_BLOCK_SECONDS)
    facts.push(`${loserWas} supply blocked ${count(loser.supplyBlockedSeconds)} s`);
  const idle = productionIdle(loser, loserPossessive);
  if (idle !== null) facts.push(idle);
  const economy = turn.economy;
  if (economy !== null) {
    const [loserBank, winnerBank] = turn.lead > 0
      ? [economy.enemyBanked, economy.ownBanked]
      : [economy.ownBanked, economy.enemyBanked];
    // Maxed out, a bank has nothing left to buy.
    if (loserBank - winnerBank >= BANK_GAP && !loser.isMaxed)
      facts.push(
        `you had ${count(economy.ownBanked)} unspent to their ${count(economy.enemyBanked)}` +
          bankReason(loser, loserPossessive, loserIsOwn),
      );
  }
  if (winner.workers - loser.workers >= WORKER_GAP)
    facts.push(`you had ${turn.own.workers} workers to their ${turn.enemy.workers}`);
  if (winner.bases > loser.bases) facts.push(`you had ${turn.own.bases} bases to their ${turn.enemy.bases}`);
  if (economy !== null) {
    const [loserIncome, winnerIncome] = turn.lead > 0
      ? [economy.enemyIncome, economy.ownIncome]
      : [economy.ownIncome, economy.enemyIncome];
    if (winnerIncome >= loserIncome * (1 + INCOME_GAP))
      facts.push(`your income ${count(economy.ownIncome)}/min to their ${count(economy.enemyIncome)}`);
  }
  return facts;
}

/** Appended to the bank fact: idle production to spend it on, or busy production too small for the income. */
function bankReason(side: TurnMacro, possessive: string, isOwn: boolean): string {
  const share = side.armyProductionIdleShare;
  if (share === null) return "";
  if (share >= BANK_IDLE_SHARE) return `, ${possessive} production idle ${Math.round(share * 100)} % of the time`;
  if (share <= BANK_BUSY_SHARE)
    return `, with ${possessive} production busy: ${isOwn ? "you" : "they"} needed more`;
  return "";
}

/** Per race, as its model measures it; null when low. */
function productionIdle(side: TurnMacro, possessive: string): string | null {
  const share = side.productionIdleShare;
  if (share === null || share < PRODUCTION_IDLE_SHARE) return null;
  const percent = `${Math.round(share * 100)} % of the time`;
  if (side.race === "Protoss") return `${possessive} Nexuses idle ${percent}`;
  if (side.race === "Terran") return `${possessive} Command Centers idle ${percent}`;
  if (side.race === "Zerg") return `${possessive} Hatcheries sat on 3+ larvae ${percent}`;
  return null;
}

/** "2,200 army and 16 workers": workers only when some died. */
function losses(army: number, workers: number): string {
  const workerText = workers > 0 ? ` and ${workers} worker${workers === 1 ? "" : "s"}` : "";
  return `${count(army)} army${workerText}`;
}

/** "84 army supply to their 112, +0/+0 to their +1/+1": only what differed enough to matter. */
function armies(own: TurnArmy, enemy: TurnArmy): string[] {
  const parts: string[] = [];
  const larger = Math.max(own.armySupply, enemy.armySupply, 1);
  if (Math.abs(own.armySupply - enemy.armySupply) / larger >= ARMY_SUPPLY_GAP)
    parts.push(`${own.armySupply} army supply to their ${enemy.armySupply}`);
  if (own.weapons !== enemy.weapons || own.armor !== enemy.armor)
    parts.push(`+${own.weapons}/+${own.armor} upgrades to their +${enemy.weapons}/+${enemy.armor}`);
  return parts;
}

/** `withKiller`: name what killed most of the own side's losses (too long for the card). */
function fightReason(fight: Fight, turn: TurningPoint, isWin: boolean, withKiller: boolean): string {
  const lost = losses(fight.own.armyLost, fight.own.workersLost);
  const killed = losses(fight.enemy.armyLost, fight.enemy.workersLost);
  const context = turn.fight === null ? [] : armies(turn.fight.own, turn.fight.enemy);
  const at = `a fight at ${gameTime(fight.startSeconds)}${context.length > 0 ? ` (${context.join(", ")})` : ""}`;
  if (isWin) return `${at} killed ${killed} for ${lost}`;
  const killer = withKiller ? turn.fight?.ownTopKiller : null;
  return `${at} cost ${lost} for ${killed}${killer ? ` (top killer: ${killer})` : ""}`;
}
