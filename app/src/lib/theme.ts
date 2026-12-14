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
};
