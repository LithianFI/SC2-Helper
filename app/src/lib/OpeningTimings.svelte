<script lang="ts">
  import {
    openingTimings,
    type OpeningFilters,
    type OpeningStep,
    type OpeningTimings,
    type ReferenceGame,
    type ReferencePlayer,
  } from "./api";
  import { describeFailure, type Failure } from "./errors";
  import ErrorNote from "./ErrorNote.svelte";
  import { endedAt, gameTime } from "./format";
  import { isOneVsOne } from "./filters";

  /** `games`: the reference games, for the matchups, openings and maps to pick from. */
  let {
    games,
    onOpenGame,
  }: {
    games: ReferenceGame[];
    onOpenGame: (gameId: number, playerId: number) => void;
  } = $props();

  const ALL_MAPS = "all";
  /** Fewer decided games than this make a win rate noise, as on My stats; shown dimmed. */
  const MIN_FEW_GAMES = 5;

  let matchup = $state("");
  let opening = $state("");
  let map = $state(ALL_MAPS);
  // Null is "any" for the filters below.
  let opponentOpening = $state<string | null>(null);
  let proPlayer = $state<string | null>(null);
  let sinceDays = $state<number | null>(null);
  let minMinutes = $state<number | null>(null);
  let isWinsOnly = $state(false);
  let timings = $state<OpeningTimings | null>(null);
  let error = $state<Failure | null>(null);
  /** Only the newest request's answer is shown, when picks change faster than answers come. */
  let request = 0;

  const SECONDS_PER_DAY = 86400;
  const SECONDS_PER_MINUTE = 60;
  const SINCE_OPTIONS = [
    { days: 91, label: "Last 3 months" },
    { days: 182, label: "Last 6 months" },
    { days: 365, label: "Last 12 months" },
  ];
  /** Openings are read from the first 6 minutes, so "6 min+" keeps only games that played theirs out. */
  const MIN_MINUTES_OPTIONS = [4, 6, 8, 10];

  /** Team games are left out: their matchups ("PPvTZ") have no openings worth timing yet. */
  const players = $derived(
    games.flatMap((game) => game.players.filter((player) => isOneVsOne(player.matchup)).map((player) => ({ game, player }))),
  );
  const matchups = $derived([...new Set(players.map(({ player }) => player.matchup))].sort());
  const inMatchup = $derived(players.filter(({ player }) => player.matchup === matchup));
  /** The matchup's openings, most played first. */
  const openings = $derived(mostCommon(inMatchup.flatMap(({ player }) => tagNames(player))));
  /** Maps of the matchup's games, so the openings table can be read per map too. */
  const maps = $derived([...new Set(inMatchup.map(({ game }) => game.map))].sort());
  const opponentOpenings = $derived(
    mostCommon(inMatchup.flatMap(({ game, player }) => opponentsOf(game, player).flatMap(tagNames))),
  );
  const proPlayers = $derived(
    [...new Set(inMatchup.map(({ player }) => player.name))].sort((first, second) => first.localeCompare(second)),
  );
  /** Ended at or after this, by the "Since" pick; for pro games only. */
  const sinceUnix = $derived(sinceDays === null ? null : Math.floor(Date.now() / 1000) - sinceDays * SECONDS_PER_DAY);
  const hasFilters = $derived(
    map !== ALL_MAPS || opponentOpening !== null || proPlayer !== null || sinceDays !== null || minMinutes !== null || isWinsOnly,
  );
  /** How often pros chose each opening in the matchup under the filters, and how it went. */
  const openingStats = $derived.by(() => {
    const picked = inMatchup.filter(({ game, player }) => isPicked(game, player));
    return openings
      .map((name) => {
        const withIt = picked.filter(({ player }) => player.tags.some((tag) => tag.name === name));
        const wins = withIt.filter(({ player }) => player.result === "Win").length;
        const losses = withIt.filter(({ player }) => player.result === "Loss").length;
        return {
          name,
          games: withIt.length,
          share: picked.length > 0 ? withIt.length / picked.length : 0,
          wins,
          losses,
        };
      })
      .filter((stat) => stat.games > 0);
  });

  function tagNames(player: ReferencePlayer): string[] {
    return player.tags.map((tag) => tag.name);
  }

  function opponentsOf(game: ReferenceGame, player: ReferencePlayer): ReferencePlayer[] {
    return game.players.filter((other) => other.team !== player.team);
  }

  /** The filters other than matchup and opening, as the timings apply them to pro games. */
  function isPicked(game: ReferenceGame, player: ReferencePlayer): boolean {
    if (map !== ALL_MAPS && game.map !== map) return false;
    if (minMinutes !== null && game.durationSeconds < minMinutes * SECONDS_PER_MINUTE) return false;
    if (sinceUnix !== null && game.endedAtUnix < sinceUnix) return false;
    if (proPlayer !== null && player.name !== proPlayer) return false;
    if (isWinsOnly && player.result !== "Win") return false;
    const theirOpening = opponentOpening;
    return theirOpening === null || opponentsOf(game, player).some((other) => tagNames(other).includes(theirOpening));
  }

  function clearFilters() {
    map = ALL_MAPS;
    opponentOpening = null;
    proPlayer = null;
    sinceDays = null;
    minMinutes = null;
    isWinsOnly = false;
  }

  function mostCommon(names: string[]): string[] {
    const counts = new Map<string, number>();
    for (const name of names) counts.set(name, (counts.get(name) ?? 0) + 1);
    return [...counts.entries()].sort(([, first], [, second]) => second - first).map(([name]) => name);
  }

  // Keep the picks valid as the lists change: a new matchup has other openings.
  $effect(() => {
    if (!matchups.includes(matchup)) matchup = matchups[0] ?? "";
  });
  $effect(() => {
    if (!openings.includes(opening)) opening = openings[0] ?? "";
  });
  $effect(() => {
    if (map !== ALL_MAPS && !maps.includes(map)) map = ALL_MAPS;
  });
  $effect(() => {
    if (opponentOpening !== null && !opponentOpenings.includes(opponentOpening)) opponentOpening = null;
  });
  $effect(() => {
    if (proPlayer !== null && !proPlayers.includes(proPlayer)) proPlayer = null;
  });

  $effect(() => {
    void games;
    load(matchup, opening, {
      map: map === ALL_MAPS ? null : map,
      opponentOpening,
      minDurationSeconds: minMinutes === null ? null : minMinutes * SECONDS_PER_MINUTE,
      proPlayer,
      sinceUnix,
      isWinsOnly,
    });
  });

  async function load(forMatchup: string, forOpening: string, filters: OpeningFilters) {
    const id = ++request;
    if (forMatchup === "" || forOpening === "") {
      timings = null;
      return;
    }
    try {
      const answer = await openingTimings(forMatchup, forOpening, filters);
      if (id !== request) return;
      timings = answer;
      error = null;
    } catch (failure) {
      if (id !== request) return;
      error = describeFailure("Could not time this opening.", failure);
    }
  }

  const PERCENT = 100;

  function percent(share: number): string {
    return `${Math.round(share * PERCENT)}%`;
  }

  function pickOnEnter(event: KeyboardEvent, name: string) {
    if (event.key === "Enter") opening = name;
  }

  const ORDINALS = ["", "", "2nd ", "3rd "];

  /** "2nd Gateway"; only structures have more than one step. */
  function stepName(step: OpeningStep): string {
    return `${ORDINALS[step.nth] ?? `${step.nth}th `}${step.name}`;
  }

  function lateBy(step: OpeningStep): string {
    if (!step.own) return "";
    return `${Math.round(step.own.medianSeconds - step.reference.highSeconds)} s past the pros' middle half`;
  }
</script>

<div class="filters">
  <label>
    Matchup
    <select bind:value={matchup}>
      {#each matchups as option (option)}
        <option value={option}>{option}</option>
      {/each}
    </select>
  </label>
  <label>
    Opening
    <select bind:value={opening}>
      {#each openings as option (option)}
        <option value={option}>{option}</option>
      {/each}
    </select>
  </label>
  <label>
    Map
    <select bind:value={map}>
      <option value={ALL_MAPS}>All</option>
      {#each maps as option (option)}
        <option value={option}>{option}</option>
      {/each}
    </select>
  </label>
</div>
<div class="filters">
  <label title="Their opening; your games are filtered by it too">
    Against
    <select bind:value={opponentOpening}>
      <option value={null}>Any opening</option>
      {#each opponentOpenings as option (option)}
        <option value={option}>{option}</option>
      {/each}
    </select>
  </label>
  <label title="Your games are filtered by it too">
    Length
    <select bind:value={minMinutes}>
      <option value={null}>Any</option>
      {#each MIN_MINUTES_OPTIONS as minutes (minutes)}
        <option value={minutes}>{minutes} min+</option>
      {/each}
    </select>
  </label>
  <span class="divider muted">Pros only:</span>
  <label>
    Player
    <select bind:value={proPlayer}>
      <option value={null}>All</option>
      {#each proPlayers as option (option)}
        <option value={option}>{option}</option>
      {/each}
    </select>
  </label>
  <label>
    Since
    <select bind:value={sinceDays}>
      <option value={null}>All time</option>
      {#each SINCE_OPTIONS as option (option.days)}
        <option value={option.days}>{option.label}</option>
      {/each}
    </select>
  </label>
  <label>
    <input type="checkbox" bind:checked={isWinsOnly} />
    Wins only
  </label>
  {#if hasFilters}
    <button class="link" onclick={clearFilters}>Clear filters</button>
  {/if}
</div>

{#if error}
  <ErrorNote failure={error} />
{/if}

{#if openingStats.length === 0 && hasFilters && matchups.length > 0}
  <p class="muted">No pro games in {matchup} match these filters.</p>
{/if}

{#if openingStats.length > 0}
  <div class="panel stats">
    <table class="data-table">
      <thead>
        <tr>
          <th>Pro openings in {matchup}{map === ALL_MAPS ? "" : ` on ${map}`}{opponentOpening === null
              ? ""
              : ` against ${opponentOpening}`}</th>
          <th class="num">Games</th>
          <th class="num" title="Share of the matchup's pro players who opened this way">Share</th>
          <th class="num">Won–lost</th>
          <th class="num">Win rate</th>
        </tr>
      </thead>
      <tbody>
        {#each openingStats as stat (stat.name)}
          {@const decided = stat.wins + stat.losses}
          <tr
            class="clickable"
            class:selected={stat.name === opening}
            class:few={decided < MIN_FEW_GAMES}
            tabindex="0"
            aria-selected={stat.name === opening}
            onclick={() => (opening = stat.name)}
            onkeydown={(event) => pickOnEnter(event, stat.name)}
          >
            <td>{stat.name}</td>
            <td class="num">{stat.games}</td>
            <td class="num">{percent(stat.share)}</td>
            <td class="num">{stat.wins}–{stat.losses}</td>
            <td class="num">{decided > 0 ? percent(stat.wins / decided) : "–"}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

{#if timings}
  {@const minGames = timings.minGames}
  <p class="muted summary">
    {timings.referenceGames} pro games and {timings.ownGames} of yours with this opening. Steps at least half the pros
    made, in the order pros start them; times are medians.
    {#if timings.ownGames < minGames}Your times show from {minGames} games.{/if}
  </p>

  {#if timings.typical}
    {@const typical = timings.typical}
    <div class="panel typical">
      <div>
        <span class="muted">Most typical pro game:</span>
        <strong>{typical.name}</strong>{#if typical.opponent}<span class="muted">{" vs "}</span>{typical.opponent}{/if}
        <span class="muted">· {typical.map} · {endedAt(typical.endedAtUnix)} · {typical.result}</span>
      </div>
      <button onclick={() => onOpenGame(typical.gameId, typical.playerId)}>Open game</button>
      <p class="muted hint">The pro build closest to all the others. Save it as a build from its game page.</p>
    </div>
  {/if}

  {#if timings.steps.length > 0}
    <div class="panel">
      <table class="data-table">
        <thead>
          <tr>
            <th>Step</th>
            <th class="num" title="Supply when pros started it">Supply</th>
            <th class="num">Pros</th>
            <th class="num" title="The middle half of pros' starts">Middle half</th>
            <th class="num">You</th>
          </tr>
        </thead>
        <tbody>
          {#each timings.steps as step (step.name + step.nth)}
            <tr>
              <td>{stepName(step)}</td>
              <td class="num">{step.reference.medianSupply}</td>
              <td class="num">{gameTime(step.reference.medianSeconds)}</td>
              <td class="num muted">
                {gameTime(step.reference.lowSeconds)}–{gameTime(step.reference.highSeconds)}
              </td>
              <td class="num" class:warn={step.isLate} title={step.isLate ? lateBy(step) : undefined}>
                {#if step.own}
                  {gameTime(step.own.medianSeconds)}{#if step.isLate}<span
                      class="flag"
                      role="img"
                      aria-label={lateBy(step)}>⚠&#xFE0E;</span
                    >{/if}
                {:else}
                  <span class="muted">–</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <p class="muted">
      Timings need at least {minGames} pro games with this opening{hasFilters ? " that match the filters" : ""}.
    </p>
  {/if}
{:else if matchups.length === 0}
  <p class="muted">No pro games with openings yet.</p>
{/if}

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-5);
    margin-bottom: var(--space-3);
  }
  .divider {
    margin-left: var(--space-3);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .stats {
    margin-bottom: var(--space-3);
  }
  /* As a picked list item. */
  .selected {
    background-color: var(--row-hover);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .few {
    opacity: 0.55;
  }
  .summary {
    margin: 0 0 var(--space-3);
  }
  .typical {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2) var(--space-4);
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }
  .hint {
    flex-basis: 100%;
    margin: 0;
  }
  td,
  th {
    padding: 6px 12px;
    white-space: nowrap;
  }
</style>
