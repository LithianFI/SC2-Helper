<script lang="ts">
  import { openingTimings, type OpeningStep, type OpeningTimings, type ReferenceGame } from "./api";
  import { describeFailure, type Failure } from "./errors";
  import ErrorNote from "./ErrorNote.svelte";
  import { endedAt, gameTime } from "./format";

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
  let timings = $state<OpeningTimings | null>(null);
  let error = $state<Failure | null>(null);
  /** Only the newest request's answer is shown, when picks change faster than answers come. */
  let request = 0;

  const players = $derived(games.flatMap((game) => game.players.map((player) => ({ game, player }))));
  const matchups = $derived([...new Set(players.map(({ player }) => player.matchup))].sort());
  /** The matchup's openings, most played first. */
  const openings = $derived(
    mostCommon(
      players.filter(({ player }) => player.matchup === matchup).flatMap(({ player }) => player.tags.map((tag) => tag.name)),
    ),
  );
  /** Maps of the matchup's games, so the openings table can be read per map too. */
  const maps = $derived(
    [...new Set(players.filter(({ player }) => player.matchup === matchup).map(({ game }) => game.map))].sort(),
  );
  /** How often pros chose each opening in the matchup (on the map), and how it went. */
  const openingStats = $derived.by(() => {
    const inMatchup = players.filter(
      ({ game, player }) => player.matchup === matchup && (map === ALL_MAPS || game.map === map),
    );
    return openings
      .map((name) => {
        const withIt = inMatchup.filter(({ player }) => player.tags.some((tag) => tag.name === name));
        const wins = withIt.filter(({ player }) => player.result === "Win").length;
        const losses = withIt.filter(({ player }) => player.result === "Loss").length;
        return {
          name,
          games: withIt.length,
          share: inMatchup.length > 0 ? withIt.length / inMatchup.length : 0,
          wins,
          losses,
        };
      })
      .filter((stat) => stat.games > 0);
  });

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
    void games;
    load(matchup, opening, map === ALL_MAPS ? null : map);
  });

  async function load(forMatchup: string, forOpening: string, forMap: string | null) {
    const id = ++request;
    if (forMatchup === "" || forOpening === "") {
      timings = null;
      return;
    }
    try {
      const answer = await openingTimings(forMatchup, forOpening, forMap);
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

{#if error}
  <ErrorNote failure={error} />
{/if}

{#if openingStats.length > 0}
  <div class="panel stats">
    <table class="data-table">
      <thead>
        <tr>
          <th>Pro openings in {matchup}{map === ALL_MAPS ? "" : ` on ${map}`}</th>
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
    <p class="muted">Timings need at least {minGames} pro games with this opening{map === ALL_MAPS ? "" : " on this map"}.</p>
  {/if}
{:else if matchups.length === 0}
  <p class="muted">No pro games with openings yet.</p>
{/if}

<style>
  .filters {
    display: flex;
    align-items: center;
    gap: var(--space-5);
    margin-bottom: var(--space-3);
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
