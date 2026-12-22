<script setup lang="ts">
import { computed } from 'vue';
import type { Component } from 'vue';
import PtDial from './pt-dial.vue';
import { gaugeSegments } from '@/lib/utils/dial';

/** Work in progress: the dial fills up, with the step and the live figures under it. */
const props = withDefaults(
  defineProps<{
    status: string;
    title: string;
    sourceLabel?: string;
    sourceValue?: string;
    progress?: number;
    /** No measurable progress: the light keeps circling over an empty dial. */
    indeterminate?: boolean;
    hint?: string;
    stats?: Array<{ label: string; value: string }>;
    icon?: Component;
    cancelLabel?: string;
    /** When false, hide the cancel control (read-only long loads). */
    cancellable?: boolean;
    /**
     * For pages that start from a dial and keep their options below it. The working dial takes
     * exactly the place of the first one, so nothing moves: no figures or hint of their own, only
     * `detail` inside the dial.
     */
    inPlace?: boolean;
    /** Second line inside the dial, for example the running time. */
    detail?: string;
  }>(),
  {
    sourceLabel: undefined,
    sourceValue: undefined,
    progress: 0,
    indeterminate: false,
    hint: undefined,
    stats: () => [],
    icon: undefined,
    cancelLabel: 'Cancel',
    cancellable: true,
    inPlace: false,
    detail: undefined,
  }
);

const emit = defineEmits<{ cancel: [] }>();

const percent = computed(() => Math.min(100, Math.max(0, Number(props.progress) || 0)));
const segments = computed(() => gaugeSegments(props.indeterminate ? 0 : percent.value));

const isPath = computed(() => (props.sourceValue || '').includes('\\'));

/** Both ends of a long path stay readable, and the line keeps its place while paths flash by. */
const displaySource = computed(() => {
  const value = (props.sourceValue || '').trim();
  const max = 64;
  if (value.length <= max) return value;
  const keep = Math.floor((max - 1) / 2);
  return `${value.slice(0, keep)}…${value.slice(-keep)}`;
});
</script>

<template>
  <div class="op" :data-in-place="inPlace || undefined">
    <div class="pt-stage">
      <PtDial :segments="segments" busy :percent="indeterminate ? undefined : percent" :label="status">
        <strong v-if="!indeterminate" class="pt-dial-value">{{ Math.round(percent) }}%</strong>
        <component :is="icon" v-else-if="icon" class="icon" :size="44" :stroke-width="1.4" aria-hidden="true" />
        <span v-if="detail" class="pt-dial-label">{{ detail }}</span>
      </PtDial>
      <h2>{{ title }}</h2>
      <p class="source" :title="sourceValue || undefined">
        <span v-if="sourceLabel">{{ sourceLabel }}</span>
        <component :is="isPath ? 'code' : 'span'" v-if="displaySource">{{ displaySource }}</component>
      </p>

      <!-- Optional live detail (for example a feed of items being read). -->
      <slot />

      <dl v-if="stats.length && !inPlace" class="stats">
        <div v-for="stat in stats" :key="stat.label">
          <dd>{{ stat.value }}</dd>
          <dt>{{ stat.label }}</dt>
        </div>
      </dl>
      <div v-if="cancellable" class="pt-stage-actions">
        <button type="button" class="pt-btn" :title="inPlace ? hint : undefined" @click="emit('cancel')">{{ cancelLabel }}</button>
      </div>
      <p v-if="hint && !inPlace" class="pt-note">{{ hint }}</p>
    </div>
  </div>
</template>

<style scoped>
.op {
  width: 100%;
  flex: none;
}
.op:not([data-in-place]) {
  display: grid;
  min-height: 0;
  flex: 1;
  /* Optical centre: a little above the middle. */
  place-content: center;
  justify-content: stretch;
  padding-bottom: 6vh;
}
.op[data-in-place] .pt-stage {
  min-height: 356px;
  padding-bottom: 12px;
}
.op[data-in-place] :is(h2, .pt-stage-actions) {
  margin-top: 12px;
}
.icon {
  color: var(--muted-foreground);
}
.source {
  display: flex;
  height: 21px;
  max-width: 100%;
  justify-content: center;
  gap: 6px;
  overflow: hidden;
  white-space: nowrap;
}
.source code {
  font-size: var(--text-small);
  line-height: 21px;
}
.stats {
  display: flex;
  justify-content: center;
  margin: 18px 0 0;
}
/* Fixed widths: growing figures must not push each other around. */
.stats > div {
  width: 128px;
}
.stats dd {
  margin: 0;
  font-size: var(--text-section);
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.stats dt {
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.pt-stage .pt-note {
  margin-top: 14px;
  font-size: var(--text-small);
}
</style>
