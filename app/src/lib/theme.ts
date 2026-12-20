// Colours for canvas charts, which can't use CSS variables directly, read from the roles in app.css.
// Read when used, not on import: app.css may not be applied yet when this module loads.
const cssColor = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

export const CHART = {
  get axis() {
    return cssColor("--muted");
  },
  get grid() {
    return cssColor("--chart-grid");
  },
  get accent() {
    return cssColor("--accent");
  },
  get muted() {
    return cssColor("--muted");
  },
  get minerals() {
    return cssColor("--minerals");
  },
  get vespene() {
    return cssColor("--vespene");
  },
  get supplyBlock() {
    return cssColor("--loss");
  },
  get probeGap() {
    return cssColor("--warn");
  },
  get productionIdle() {
    return cssColor("--production-idle");
  },
  get productionIdleBand() {
    return cssColor("--production-idle-band");
  },
  get supplyBlockBand() {
    return cssColor("--supply-block-band");
  },
  get probeGapBand() {
    return cssColor("--probe-gap-band");
  },
  get benchmark() {
    return cssColor("--benchmark");
  },
  get benchmarkBand() {
    return cssColor("--benchmark-band");
  },
  get enemy() {
    return cssColor("--enemy-line");
  },
  get fightBand() {
    return cssColor("--fight-band");
  },
  get timeCursor() {
    return cssColor("--time-cursor");
  },
  get compareSecond() {
    return cssColor("--compare-second");
  },
};

/** Page roles for drawing a whole card on a canvas (the exported game summary). */
export const CARD = {
  get background() {
    return cssColor("--panel-solid");
  },
  get border() {
    return cssColor("--border-strong");
  },
  get text() {
    return cssColor("--text");
  },
  get muted() {
    return cssColor("--muted");
  },
  get accent() {
    return cssColor("--accent");
  },
  get win() {
    return cssColor("--win");
  },
  get loss() {
    return cssColor("--loss");
  },
  get fontFamily() {
    return getComputedStyle(document.body).fontFamily;
  },
};
