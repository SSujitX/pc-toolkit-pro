<script setup lang="ts">
import { computed } from 'vue';
import type { RingTone } from './care-ui';

/** One segment per check. The colours come from the caller; while work runs, light keeps circling
 *  over the ring so a slow check never looks stuck. Pure CSS, no SVG. */
const props = withDefaults(
  defineProps<{
    segments: readonly RingTone[];
    size?: number;
    thickness?: number;
    busy?: boolean;
    /** Percentage for assistive technology; leave out for a decorative ring. */
    percent?: number;
  }>(),
  { size: 200, thickness: 14, busy: false, percent: undefined }
);

const COLORS: Record<RingTone, string> = {
  off: 'var(--cell-empty)',
  on: 'var(--primary)',
  running: 'color-mix(in oklab, var(--primary) 45%, var(--cell-empty))',
  done: 'var(--primary)',
  found: 'var(--reclaim)',
  failed: 'var(--destructive)',
  skipped: 'color-mix(in oklab, var(--muted-foreground) 45%, var(--cell-empty))',
};

const style = computed(() => {
  const count = Math.max(1, props.segments.length);
  const step = 360 / count;
  // The gap is a fixed width on the outer edge, whatever the size of the ring.
  const gap = count > 1 ? Math.min(step / 3, (3 / (Math.PI * props.size)) * 360) : 0;
  const stops = props.segments.map((tone, i) => {
    const from = i * step + gap / 2;
    const to = (i + 1) * step - gap / 2;
    return `transparent ${from}deg, ${COLORS[tone]} ${from}deg ${to}deg, transparent ${to}deg`;
  });
  return {
    '--ring-size': `${props.size}px`,
    '--ring-thickness': `${props.thickness}px`,
    '--ring-colors': `conic-gradient(from 0deg, ${stops.join(', ')})`,
  };
});
</script>

<template>
  <div
    class="care-ring"
    :style="style"
    :role="percent === undefined ? undefined : 'progressbar'"
    :aria-valuenow="percent === undefined ? undefined : Math.round(percent)"
    :aria-valuemin="percent === undefined ? undefined : 0"
    :aria-valuemax="percent === undefined ? undefined : 100"
  >
    <div class="care-ring-track" aria-hidden="true">
      <div v-if="busy" class="care-ring-light" />
    </div>
    <div class="care-ring-center">
      <slot />
    </div>
  </div>
</template>

<style scoped>
.care-ring {
  position: relative;
  width: var(--ring-size);
  height: var(--ring-size);
  flex: none;
}
.care-ring-track {
  position: absolute;
  inset: 0;
  overflow: hidden;
  border-radius: 50%;
  background: var(--ring-colors);
  -webkit-mask: radial-gradient(
    farthest-side,
    transparent calc(100% - var(--ring-thickness)),
    #000 calc(100% - var(--ring-thickness) + 0.5px)
  );
  mask: radial-gradient(
    farthest-side,
    transparent calc(100% - var(--ring-thickness)),
    #000 calc(100% - var(--ring-thickness) + 0.5px)
  );
}
.care-ring-light {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background: conic-gradient(from 0deg, transparent 250deg, color-mix(in oklab, white 60%, transparent) 350deg, transparent 360deg);
  animation: pt-spin 1.4s linear infinite;
}
.care-ring-center {
  position: absolute;
  inset: calc(var(--ring-thickness) + 8px);
  display: grid;
  place-items: center;
  border-radius: 50%;
  text-align: center;
}
@media (prefers-reduced-motion: reduce) {
  .care-ring-light {
    animation-duration: 3.4s;
  }
}
</style>
