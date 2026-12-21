<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    gameDetail,
    listOpponents,
    saveExport,
    storedId,
    type ExportKind,
    type GameDetail,
    type GameRef,
    type GamePhases,
    type GameRow,
    type GameTime,
    type MatchupTargets,
    type OpponentRow,
  } from "./api";
  import { targetLine } from "./workerTargets";
  import GameTimePicker from "./GameTimePicker.svelte";
  import { WHOLE_GAME, minuteSpan } from "./timeRange";
  import { exportFileStem, gameCardPng, gameJson } from "./gameExport";
  import OpponentNotes from "./OpponentNotes.svelte";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import SaveBuildPanel from "./SaveBuildPanel.svelte";
  import TagChips from "./TagChips.svelte";
  import BuildTable from "./BuildTable.svelte";
  import ComparePicker from "./ComparePicker.svelte";
  import ComparePage from "./ComparePage.svelte";
  import { endedAt, gameTime } from "./format";
  import TimeChart from "./TimeChart.svelte";
  import WinChanceSection from "./WinChanceSection.svelte";
  import ArmySection from "./ArmySection.svelte";
  import Timeline from "./Timeline.svelte";
  import PlanCheck from "./PlanCheck.svelte";
  import GameStateSection from "./GameStateSection.svelte";
  import { provideTimeCursor } from "./timeCursor";
  import { CHART } from "./theme";
  import { TILE_GROUPS, gameTiles } from "./gameTiles";
  import StatTile from "./StatTile.svelte";
  import { MIN_BENCHMARK_GAMES, benchmarkLookup } from "./trends";
  import { turnSummary } from "./turningPoint";

  /** `game` is a stored game or an opened replay file. `row` is given for the owner's own games, which are then compared with `proRows`.
   * `backLabel` names where `onBack` goes, e.g. "Opponents". `playerId` picks whose view to show
   * first (e.g. the player a reference filter matched); by default the owner's. `timeFilter` is the
   * part of the game the figures cover, shared with the lists; without it, the whole game. */
  let {
    game,
    playerId = null,
    onBack,
    backLabel,
    row = null,
    proRows = [],
    onOpenOpponent = () => {},
    timeFilter = null,
    workerTargets = [],
    compareChoices = [],
  }: {
    game: GameRef;
    playerId?: number | null;
    onBack: () => void;
    backLabel: string;
    row?: GameRow | null;
    proRows?: GameRow[];
    onOpenOpponent?: (toon: string) => void;
    workerTargets?: MatchupTargets[];
    /** Games offered to compare this one with: the owner's, newest first. */
    compareChoices?: GameRow[];
    timeFilter?: { time: GameTime; phases: GamePhases; onChange: (time: GameTime) => void } | null;
  } = $props();

  const span = $derived(timeFilter === null ? WHOLE_GAME : minuteSpan(timeFilter.time, timeFilter.phases));

  let detail = $state<GameDetail | null>(null);
  /** The shown player's matchup's worker targets. */
  const targets = $derived(workerTargets.find((entry) => entry.matchup === detail?.matchup)?.targets ?? []);
  let isSavingBuild = $state(false);
  let isPickingCompare = $state(false);
  /** The game this one is being compared with, and whose view; the compare page shows while set. */
  let comparedGame = $state<{ game: GameRef; playerId: number | null } | null>(null);
  let loadError = $state<Failure | null>(null);
  /** This game's opponents as the opponent database knows them (own games only). */
  let opponents = $state<OpponentRow[]>([]);
  /** Opponents whose note editor is open. */
  let editingToons = $state<string[]>([]);
  /** Whose build shows beside the shown player's, in team games; by default the first opponent's. */
  let opponentBuildId = $state<number | null>(null);
  const opponentBuild = $derived(
    detail?.opponentBuilds.find((entry) => entry.playerId === opponentBuildId) ?? detail?.opponentBuilds[0] ?? null,
  );

  const CHART_HEIGHT = 160;
  /** The game state opens here: past the opening, with armies out in most games. */
  const STATE_START_SECONDS = 300;

  /** The moment the game state shows, marked on the timeline and charts. */
  const timeCursor = $state({ seconds: STATE_START_SECONDS });
  provideTimeCursor(timeCursor);
  $effect(() => {
    if (detail !== null && timeCursor.seconds > detail.durationSeconds) {
      timeCursor.seconds = Math.floor(detail.durationSeconds);
    }
  });
  const SECONDS_PER_MINUTE = 60;
  const MESSAGE_MILLISECONDS = 5000;
  const EXPORT_FILTERS: Record<ExportKind, { name: string; extensions: string[] }> = {
    png: { name: "PNG image", extensions: ["png"] },
    json: { name: "JSON", extensions: ["json"] },
  };

  /** A confirmation such as "Saved …"; it fades after a few seconds. */
  let message = $state<string | null>(null);
  let exportError = $state<Failure | null>(null);

  $effect(() => {
    if (message === null) return;
    const timer = setTimeout(() => (message = null), MESSAGE_MILLISECONDS);
    return () => clearTimeout(timer);
  });

  /** Asks where to save, then writes the summary card or the figures there. */
  async function exportAs(kind: ExportKind) {
    if (detail === null) return;
    try {
      const path = await save({ defaultPath: `${exportFileStem(detail)}.${kind}`, filters: [EXPORT_FILTERS[kind]] });
      if (path === null) return;
      const contents =
        kind === "png" ? await gameCardPng(detail, tiles) : new TextEncoder().encode(gameJson(detail, row, tiles));
      message = `Saved ${await saveExport(path, kind, contents)}.`;
      exportError = null;
    } catch (error) {
      exportError = describeFailure("Could not export the game.", error);
    }
  }

  /** Only the owner's played games are compared with pros. */
  const comparedRow = $derived(row !== null && row.kind === "played" ? row : null);
  const proBenchmark = $derived(benchmarkLookup(proRows));
  const tiles = $derived(
    detail === null
      ? []
      : gameTiles(detail, comparedRow, span, targets).map((spec) => ({
          ...spec,
          pro: spec.metric === null || comparedRow === null ? null : proBenchmark(spec.metric, comparedRow.matchup),
        })),
  );
  const hasProComparison = $derived(tiles.some((tile) => tile.pro !== null));
  const tileGroups = $derived(
    TILE_GROUPS.map((name) => ({
      name,
      tiles: tiles.filter((tile) => tile.group === name).map(({ group, ...tile }) => tile),
    })).filter((group) => group.tiles.length > 0),
  );

  function toggleNotes(toon: string) {
    editingToons = editingToons.includes(toon)
      ? editingToons.filter((open) => open !== toon)
      : [...editingToons, toon];
  }

  /** Keeps the one-line summary in step with what the editor saved. */
  function updateOpponent(toon: string, note: string, labels: string[]) {
    opponents = opponents.map((opponent) => (opponent.toon === toon ? { ...opponent, note, labels } : opponent));
  }

  function loadOpponents(toons: string[]) {
    listOpponents().then(
      (all) => (opponents = all.filter((opponent) => toons.includes(opponent.toon))),
      (error) => (loadError = describeFailure("Could not load this game's opponents.", error)),
    );
  }

  function loadDetail(wantedPlayerId: number | null) {
    gameDetail(game, wantedPlayerId).then(
      (loaded) => {
        detail = loaded;
        if (row !== null) loadOpponents(loaded.opponentToons);
      },
      (error) => (loadError = describeFailure("Could not load this game.", error)),
    );
  }

  /** The other player in a 1v1, whose rating shows next to their name. */
  const turn = $derived(detail ? turnSummary(detail) : null);

  const opponentId = $derived(detail?.players.find((player) => player.playerId !== detail?.playerId)?.playerId ?? null);

  /** " (3941)" after a name in 1v1s; team games carry each player's 1v1 rating, not a team one. */
  function mmrText(id: number | null): string {
    if (detail === null || detail.players.length !== 2) return "";
    const mmr = detail.players.find((player) => player.playerId === id)?.mmr ?? null;
    return mmr === null ? "" : ` (${mmr})`;
  }

  /** Names for the two sides: the players in a 1v1, else the shown player's team and the rest. */
  const armyLabels = $derived(
    detail === null || detail.players.length === 2
      ? { ownLabel: detail?.playerName ?? "", enemyLabel: detail?.opponents[0] ?? "Opponent" }
      : { ownLabel: `${detail.playerName}'s team`, enemyLabel: "Opponents" },
  );

  onMount(() => loadDetail(playerId));
</script>

{#if comparedGame !== null && detail !== null}
  <ComparePage
    sides={[
      { game, playerId: detail.playerId },
      comparedGame,
    ]}
    backLabel="Game"
    onBack={() => (comparedGame = null)}
    {timeFilter}
    {workerTargets}
  />
{:else}
<main>
  <div class="top">
    <button onclick={onBack}>← {backLabel}</button>
    {#if detail}
      <h2>
        {detail.map} · {detail.matchup}
        <span class={detail.result.toLowerCase()}>{detail.result}</span>
      </h2>
      <div class="actions">
        <button onclick={() => exportAs("png")} title="A summary card to share, e.g. in chat">Export image…</button>
        <button onclick={() => exportAs("json")} title="All of this game's figures, for tools">Export JSON…</button>
        {#if !isPickingCompare}<button onclick={() => (isPickingCompare = true)}>Compare with…</button>{/if}
        {#if !isSavingBuild}<button onclick={() => (isSavingBuild = true)}>Save as build…</button>{/if}
      </div>
    {/if}
  </div>
  {#if exportError}<ErrorNote failure={exportError} />{/if}
  <div role="status">{#if message}<p class="muted message" transition:fade>{message}</p>{/if}</div>

  {#if loadError}
    <ErrorNote failure={loadError} />
  {:else if !detail}
    <p class="muted">Loading…</p>
  {:else}
    <p class="meta">
      <span class="muted">
        {endedAt(detail.endedAtUnix)} · {gameTime(detail.durationSeconds)} ·
        {detail.playerName}{mmrText(detail.playerId)} vs {detail.opponents.join(", ") || "nobody"}{mmrText(opponentId)}
      </span>
      {#if "file" in game}<span class="muted" title={game.file}>· opened from a file, not in your library</span>{/if}
      {#if !detail.isOwner}
        <label class="shown-player">
          <span class="muted">Showing</span>
          <select value={detail.playerId} onchange={(event) => loadDetail(Number(event.currentTarget.value))}>
            {#each detail.players as player (player.playerId)}
              <option value={player.playerId}>{player.name} ({player.race})</option>
            {/each}
          </select>
        </label>
      {/if}
      {#each [{ label: detail.playerName, isOwn: true }, { label: "Opponent", isOwn: false }] as side (side.isOwn)}
        {@const tags = detail.tags.filter((tag) => tag.isOwn === side.isOwn)}
        {#if tags.length > 0}<span><span class="muted">{side.label}:</span> <TagChips {tags} showTimes /></span>{/if}
      {/each}
    </p>
    {#if turn}
      <section class="decided" aria-label="What decided the game">
        <p>
          <span class="muted">Decided:</span>
          <strong class={turn.isWin ? "win" : "loss"}>{turn.headline}</strong>
          <span class="muted" title="Lead in resources invested (spent on what is still alive), you minus your opponent"
            >({turn.lead})</span
          >
        </p>
        {#if turn.fight !== null || turn.facts.length > 0}
          <ul>
            {#if turn.fight !== null}<li>{turn.fight}</li>{/if}
            {#each turn.facts as fact (fact)}<li>{fact}</li>{/each}
          </ul>
        {:else}
          <p class="muted">{turn.reason}</p>
        {/if}
      </section>
    {/if}

    {#each opponents as opponent (opponent.toon)}
      {@const isEditing = editingToons.includes(opponent.toon)}
      <section class="panel opponent">
        <div class="opponent-head">
          <strong>{opponent.name}</strong>
          <span class="muted nowrap">
            played {opponent.games} {opponent.games === 1 ? "time" : "times"} ({opponent.wins}–{opponent.losses})
            {#if opponent.mmr !== null}· latest MMR {opponent.mmr}{/if}
          </span>
          {#each opponent.labels as label (label)}<span class="chip">{label}</span>{/each}
          <span class="note muted" title={opponent.note}>{isEditing ? "" : opponent.note}</span>
          <button onclick={() => toggleNotes(opponent.toon)} aria-expanded={isEditing}>
            {isEditing ? "Close notes" : opponent.note || opponent.labels.length > 0 ? "Edit notes" : "Add notes"}
          </button>
          <button onclick={() => onOpenOpponent(opponent.toon)}>Open in Opponents</button>
        </div>
        {#if isEditing}
          <div class="opponent-notes">
            <OpponentNotes {opponent} onChange={(note, labels) => updateOpponent(opponent.toon, note, labels)} />
          </div>
        {/if}
      </section>
    {/each}

    {#if timeFilter !== null}
      <div class="game-time">
        <GameTimePicker time={timeFilter.time} phases={timeFilter.phases} onChange={timeFilter.onChange} />
        {#if span.from * SECONDS_PER_MINUTE >= detail.durationSeconds}
          <span class="muted">The game ended before {span.from}:00, so there are no figures for this part.</span>
        {/if}
      </div>
    {/if}
    <section class="panel tiles" aria-label="Game figures">
      {#each tileGroups as group (group.name)}
        <div class="group">
          <h3 class="heading">{group.name}</h3>
          <div class="group-tiles">
            {#each group.tiles as tile (tile.label)}
              <StatTile {...tile} />
            {/each}
          </div>
        </div>
      {/each}
    </section>
    {#if comparedRow !== null && !hasProComparison}
      <p class="muted">
        {proRows.length === 0
          ? "Add reference replays on the Benchmarks tab to compare with pros."
          : `Fewer than ${MIN_BENCHMARK_GAMES} pro games in ${comparedRow.matchup} to compare with.`}
      </p>
    {/if}

    {#if isPickingCompare}
      <ComparePicker
        games={compareChoices}
        currentId={storedId(game)}
        matchup={detail.matchup}
        openings={detail.tags.filter((tag) => tag.isOwn).map((tag) => tag.name)}
        onPick={(picked, playerId) => {
          isPickingCompare = false;
          comparedGame = { game: picked, playerId };
        }}
        onClose={() => (isPickingCompare = false)}
      />
    {/if}

    {#if isSavingBuild}
      {#key detail.playerId}
        <SaveBuildPanel {game} shownPlayerId={detail.playerId} onClose={() => (isSavingBuild = false)} />
      {/key}
    {/if}

    <div class="layout" class:with-opponent={opponentBuild !== null}>
      <div class="charts">
        <Timeline
          durationSeconds={detail.durationSeconds}
          lanes={[
            { label: "Supply blocked", ranges: detail.supplyBlocks, color: CHART.supplyBlock },
            ...(detail.race === "Protoss" || detail.race === "Terran"
              ? [
                  { label: "Worker gaps", ranges: detail.probeGaps, color: CHART.probeGap },
                  { label: "Production idle", ranges: detail.productionIdle, color: CHART.productionIdle },
                ]
              : []),
          ]}
        />
        {#if detail.winChance}
          {#key detail.playerId}
            <WinChanceSection
              winChance={detail.winChance}
              fights={detail.army.fights}
              playerLabel={detail.playerName}
              chartHeight={CHART_HEIGHT}
            />
          {/key}
        {/if}
        <GameStateSection
          players={detail.gameState}
          minimap={detail.minimap}
          durationSeconds={detail.durationSeconds} cursor={timeCursor} />
        {#key detail.playerId}
          <PlanCheck {game} playerId={detail.playerId} matchup={detail.matchup} />
        {/key}
        <div class="pair">
          <TimeChart
            title="Workers"
            height={CHART_HEIGHT}
            seconds={detail.series.seconds}
            lines={[
              { label: "Workers", values: detail.series.workers, color: CHART.accent },
              ...(targets.length > 0
                ? [{ label: "Target", values: targetLine(detail.series.seconds, targets), color: CHART.muted, isDashed: true }]
                : []),
            ]}
            bands={{ ranges: detail.probeGaps, color: CHART.probeGapBand }}
          />
          <TimeChart
            title="Supply"
            height={CHART_HEIGHT}
            seconds={detail.series.seconds}
            lines={[
              { label: "Used", values: detail.series.supplyUsed, color: CHART.accent },
              { label: "Cap", values: detail.series.supplyCap, color: CHART.muted, isDashed: true },
            ]}
            bands={{ ranges: detail.supplyBlocks, color: CHART.supplyBlockBand }}
          />
        </div>
        <TimeChart
          title="Bank (unspent)"
          height={CHART_HEIGHT}
          seconds={detail.series.seconds}
          lines={[
            { label: "Minerals", values: detail.series.minerals, color: CHART.minerals },
            { label: "Vespene", values: detail.series.vespene, color: CHART.vespene },
          ]}
          bands={{ ranges: detail.productionIdle, color: CHART.productionIdleBand }}
        />
        {#key detail.playerId}
          <ArmySection
            army={detail.army}
            chartHeight={CHART_HEIGHT}
            {...armyLabels}
            decidingFight={detail.turningPoint?.fightIndex ?? null}
          />
        {/key}
      </div>

      <!-- One scroll for both builds, so they stay side by side. -->
      <div class="builds">
        <section class="build panel" aria-label="Build order of {detail.playerName}">
          <h3 class="heading" title={detail.playerName}>{detail.playerName}</h3>
          <BuildTable steps={detail.build} />
        </section>
        {#if opponentBuild !== null}
          <section class="build panel" aria-label="Build order of {opponentBuild.name}">
            {#if detail.opponentBuilds.length > 1}
              <select
                class="build-picker"
                aria-label="Opponent whose build is shown"
                value={opponentBuild.playerId}
                onchange={(event) => (opponentBuildId = Number(event.currentTarget.value))}
              >
                {#each detail.opponentBuilds as entry (entry.playerId)}
                  <option value={entry.playerId}>{entry.name} ({entry.race})</option>
                {/each}
              </select>
            {:else}
              <h3 class="heading" title={opponentBuild.name}>{opponentBuild.name}</h3>
            {/if}
            <BuildTable steps={opponentBuild.build} />
          </section>
        {/if}
      </div>
    </div>
  {/if}
</main>
{/if}


<style>
  .game-time {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin-bottom: var(--space-2);
  }
  main {
    padding: var(--space-3) var(--space-4);
  }
  .top {
    display: flex;
    align-items: center;
    gap: var(--space-4);
  }
  .top h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 500;
  }
  .actions {
    margin-left: auto;
    display: flex;
    gap: var(--space-2);
  }
  .message {
    margin: var(--space-2) 0 0;
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-1) var(--space-5);
    margin: var(--space-2) 0 var(--space-3);
  }
  .decided {
    margin: 0 0 var(--space-3);
  }
  .decided p {
    margin: 0;
  }
  .decided ul {
    margin: var(--space-1) 0 0;
    padding-left: var(--space-5);
  }
  .opponent {
    padding: var(--space-2) var(--space-3);
    margin-bottom: var(--space-3);
  }
  .opponent-head {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  /* The note's first line; the whole note is in its tooltip and the editor. */
  .note {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .opponent-notes {
    margin-top: var(--space-2);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }
  .group {
    padding: 0 var(--space-4);
    border-left: 1px solid var(--border);
  }
  .group:first-child {
    padding-left: 0;
    border-left: none;
  }
  .group:last-child {
    padding-right: 0;
  }
  .group-tiles {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--space-4);
    align-items: start;
  }
  .layout.with-opponent .builds {
    grid-auto-columns: 250px;
  }
  .charts {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .pair {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: var(--space-3);
  }
  /* Stays in view while the charts scroll past. */
  .builds {
    position: sticky;
    top: calc(var(--header-height) + var(--space-3));
    max-height: calc(100vh - var(--header-height) - 2 * var(--space-3));
    overflow-y: auto;
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 260px;
    gap: var(--space-3);
    align-items: start;
  }
  .build {
    padding: 0 var(--space-3) var(--space-2);
  }
  /* Names stay in view while the builds scroll. */
  .build .heading,
  .build-picker {
    position: sticky;
    top: 0;
    z-index: 1;
  }
  .build .heading {
    margin: 0;
    padding: var(--space-2) 0;
    background: var(--panel-solid);
  }
  .build .heading {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .build-picker {
    width: 100%;
    margin: var(--space-2) 0;
  }
  /* Sits in the line of game facts, so no taller than its text. */
  .shown-player select {
    padding-top: 0;
    padding-bottom: 0;
  }
</style>
