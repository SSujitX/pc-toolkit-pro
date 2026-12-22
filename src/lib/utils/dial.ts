/** What one segment of a dial says. The dial maps each tone to one colour. */
export type DialTone = 'off' | 'ready' | 'on' | 'running' | 'done' | 'found' | 'failed' | 'skipped';

/** Segments of a dial that shows an amount, not single items. */
export const GAUGE_SEGMENTS = 48;

/** A gauge: whole segments only, and anything above zero lights at least one. */
export function gaugeSegments(percent: number, tone: DialTone = 'on', count = GAUGE_SEGMENTS): DialTone[] {
  const share = Math.min(100, Math.max(0, percent)) / 100;
  const lit = share > 0 ? Math.max(1, Math.round(share * count)) : 0;
  return Array.from({ length: count }, (_, i) => (i < lit ? tone : 'off'));
}
