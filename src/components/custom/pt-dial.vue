<script setup lang="ts">
import { computed } from 'vue';
import type { DialTone } from '@/lib/utils/dial';

/**
 * The segmented dial in the middle of every page that does something: the scan button, progress,
 * a gauge or a countdown. A segment is either one item (a check, an area) or an equal share of
 * the whole. While `busy`, light keeps circling over the segments, so slow work never looks stuck.
 */
const props = withDefaults(
  defineProps<{
    segments: readonly DialTone[];
    size?: number;
    thickness?: number;
    busy?: boolean;
    /** Percentage for assistive technology; leave out for a decorative dial. */
    percent?: number;
    /** Name of the value, read together with `percent`. */
    label?: string;
    /** Segment to lift, for example the one that belongs to the hovered option. */
    highlight?: number | null;
    /** Segments can be clicked. The page must offer the same choice to the keyboard. */
    pickable?: boolean;
  }>(),
  { size: 216, thickness: 14, busy: false, percent: undefined, label: undefined, highlight: null, pickable: false }
);

const emit = defineEmits<{ pick: [index: number] }>();

/** Room for a lifted segment, so it never leaves the drawing. */
const LIFT = 4;

const geometry = computed(() => {
  const count = Math.max(1, props.segments.length);
  const radius = (props.size - props.thickness) / 2 - LIFT;
  const step = (2 * Math.PI) / count;
  // The gap has a fixed width in pixels: wider between a few items, fine between many shares.
  const gap = count > 1 ? (count > 20 ? 2.5 : 5) / radius : 0;
  return { count, radius, step, gap };
});

const arcs = computed(() => {
  const { radius, step, gap } = geometry.value;
  const centre = props.size / 2;
  const point = (angle: number) =>
    `${(centre + radius * Math.sin(angle)).toFixed(2)} ${(centre - radius * Math.cos(angle)).toFixed(2)}`;
  const arc = `A ${radius} ${radius} 0`;
  // One segment is a full circle, and an arc that ends where it starts is not drawn at all.
  if (props.segments.length === 1) {
    return [{ tone: props.segments[0], path: `M ${point(0)} ${arc} 0 1 ${point(Math.PI)} ${arc} 0 1 ${point(0)}` }];
  }
  return props.segments.map((tone, i) => {
    const from = i * step + gap / 2;
    const to = (i + 1) * step - gap / 2;
    return { tone, path: `M ${point(from)} ${arc} ${to - from > Math.PI ? 1 : 0} 1 ${point(to)}` };
  });
});

/** Cuts the circling light into the same segments as the dial. */
const lightMask = computed(() => {
  const { step, gap } = geometry.value;
  const deg = (rad: number) => `${((rad * 180) / Math.PI).toFixed(3)}deg`;
  const segments = `repeating-conic-gradient(from ${deg(gap / 2)}, #000 0 ${deg(step - gap)}, transparent ${deg(step - gap)} ${deg(step)})`;
  const ring = `radial-gradient(farthest-side, transparent calc(100% - ${props.thickness}px), #000 calc(100% - ${props.thickness}px + 0.5px))`;
  return `${ring}, ${segments}`;
});
</script>

<template>
  <div
    class="dial"
    :style="{ width: `${size}px`, height: `${size}px`, '--thickness': `${thickness}px`, '--lift': `${LIFT}px` }"
    :role="percent === undefined ? undefined : busy ? 'progressbar' : 'meter'"
    :aria-label="percent === undefined ? undefined : label"
    :aria-valuenow="percent === undefined ? undefined : Math.round(percent)"
    :aria-valuemin="percent === undefined ? undefined : 0"
    :aria-valuemax="percent === undefined ? undefined : 100"
  >
    <svg :width="size" :height="size" :viewBox="`0 0 ${size} ${size}`" aria-hidden="true">
      <path
        v-for="(arc, i) in arcs"
        :key="i"
        :d="arc.path"
        :data-tone="arc.tone"
        :data-lifted="highlight === i || undefined"
        :data-pickable="pickable || undefined"
        @click="pickable && emit('pick', i)"
      />
    </svg>
    <div v-if="busy" class="light" aria-hidden="true" :style="{ maskImage: lightMask, WebkitMaskImage: lightMask }">
      <span />
    </div>
    <div class="centre"><slot /></div>
  </div>
</template>

<style scoped>
.dial {
  position: relative;
  flex: none;
}
svg {
  display: block;
}
path {
  fill: none;
  stroke: var(--cell-empty);
  stroke-width: var(--thickness);
  transition:
    stroke 0.24s ease,
    stroke-width 0.14s ease;
}
path[data-tone='on'],
path[data-tone='done'] {
  stroke: var(--data);
}
/* Will be part of the work once it starts: clearly there, clearly not done yet. */
path[data-tone='ready'] {
  stroke: color-mix(in oklab, var(--data) 46%, var(--cell-empty));
}
path[data-tone='running'] {
  stroke: var(--data);
  animation: running 1.1s ease-in-out infinite alternate;
}
@keyframes running {
  to {
    stroke: color-mix(in oklab, var(--data) 40%, var(--cell-empty));
  }
}
path[data-tone='found'] {
  stroke: var(--reclaim);
}
path[data-tone='failed'] {
  stroke: var(--destructive);
}
path[data-tone='skipped'] {
  stroke: color-mix(in oklab, var(--muted-foreground) 45%, var(--cell-empty));
}
path[data-lifted] {
  stroke-width: calc(var(--thickness) + 2 * var(--lift));
}
path[data-pickable] {
  cursor: pointer;
}
path[data-pickable]:hover {
  stroke: color-mix(in oklab, var(--data) 70%, var(--foreground));
  stroke-width: calc(var(--thickness) + 2 * var(--lift));
}
/* Only a rotation, so it runs on the compositor and stays smooth while the page is busy. */
.light {
  position: absolute;
  inset: var(--lift);
  border-radius: 50%;
  mask-composite: intersect;
  -webkit-mask-composite: source-in;
}
.light > span {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  background: conic-gradient(transparent 270deg, color-mix(in oklab, white 38%, transparent) 356deg, transparent 360deg);
  animation: pt-spin 1.5s linear infinite;
  will-change: rotate;
}
.centre {
  position: absolute;
  inset: calc(var(--thickness) + var(--lift) + 10px);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  text-align: center;
}
@media (prefers-reduced-motion: reduce) {
  path {
    transition: none;
  }
  .light > span {
    animation-duration: 3.6s;
  }
}
</style>
