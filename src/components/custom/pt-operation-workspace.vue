<script setup lang="ts">
import { computed } from 'vue';
import type { Component } from 'vue';

const props = withDefaults(
  defineProps<{
    status: string;
    title: string;
    sourceLabel?: string;
    sourceValue?: string;
    sourceIcon?: Component;
    progress?: number;
    /** No measurable progress: a segment sweeps across the bar instead of a percent fill. */
    indeterminate?: boolean;
    hint?: string;
    stats?: Array<{ label: string; value: string }>;
    icon?: Component;
    cancelLabel?: string;
    /** When false, hide the cancel control (read-only long loads). */
    cancellable?: boolean;
  }>(),
  {
    sourceLabel: undefined,
    sourceValue: undefined,
    sourceIcon: undefined,
    progress: 0,
    indeterminate: false,
    hint: undefined,
    stats: () => [],
    icon: undefined,
    cancelLabel: 'Cancel',
    cancellable: true,
  }
);

const emit = defineEmits<{ cancel: [] }>();

const progressClamped = computed(() =>
  Math.min(100, Math.max(0, Number(props.progress) || 0))
);

const isPath = computed(() => (props.sourceValue || '').includes('\\'));

/** Keep the path row visually stable while deep paths flash by. */
const displaySource = computed(() => {
  const value = (props.sourceValue || '').trim();
  if (!value) return '';
  const max = 56;
  if (value.length <= max) return value;
  const keep = Math.floor((max - 1) / 2);
  return `${value.slice(0, keep)}…${value.slice(-keep)}`;
});
</script>

<template>
  <div class="op-stage">
    <div class="op-card pt-panel">
      <div class="op-head">
        <!-- Working spinner: always turning, never tied to the percentage on the bar below. -->
        <span
          class="working"
          role="progressbar"
          :aria-valuenow="indeterminate ? undefined : Math.round(progressClamped)"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-label="status"
        >
          <span class="pt-spinner" aria-hidden="true" />
          <component :is="icon" v-if="icon" class="working-icon" :size="17" :stroke-width="1.9" aria-hidden="true" />
        </span>
        <div class="op-copy">
          <h2>{{ title }}</h2>
          <p v-if="sourceLabel || displaySource" class="source" :title="sourceValue || undefined">
            <span v-if="sourceLabel">{{ sourceLabel }}</span>
            <!-- Paths get the path face; a step name is ordinary text. -->
            <component :is="isPath ? 'code' : 'span'" v-if="displaySource" class="value">{{ displaySource }}</component>
          </p>
        </div>
      </div>

      <div class="bar-row">
        <div class="pt-cells" data-busy="true" aria-hidden="true">
          <span v-if="!indeterminate" class="fill" :style="{ '--value': progressClamped }" />
          <span v-else class="sweep" />
        </div>
        <span v-if="!indeterminate" class="pt-figure bar-percent">{{ Math.round(progressClamped) }}%</span>
      </div>

      <!-- Optional live detail (for example a feed of items being read). -->
      <slot />

      <div v-if="stats?.length || cancellable" class="op-foot">
        <dl class="stats">
          <div v-for="stat in stats" :key="stat.label">
            <dt>{{ stat.label }}</dt>
            <dd class="pt-figure">{{ stat.value }}</dd>
          </div>
        </dl>
        <button v-if="cancellable" type="button" class="pt-btn" @click="emit('cancel')">
          {{ cancelLabel }}
        </button>
      </div>

      <p v-if="hint" class="pt-note hint">{{ hint }}</p>
    </div>
  </div>
</template>

<style scoped>
.op-stage {
  display: grid;
  place-items: center;
  width: 100%;
  height: 100%;
  min-height: 0;
  padding: 16px;
  animation: op-fade-in 180ms ease-out;
}
.op-card {
  width: min(580px, 100%);
  padding: 22px 24px;
  /* Path and figure updates must not shift the centered panel. */
  contain: layout style;
}
.op-head {
  display: flex;
  align-items: center;
  gap: 14px;
}
.working {
  position: relative;
  display: grid;
  width: 42px;
  height: 42px;
  flex: none;
  place-items: center;
  color: var(--primary);
}
.working .pt-spinner {
  --spinner-size: 42px;
  --spinner-width: 3px;
  position: absolute;
  inset: 0;
}
.op-copy {
  min-width: 0;
  flex: 1;
}
.op-copy h2 {
  margin: 0;
  font-size: 1.125rem;
  line-height: 1.3;
}
.source {
  display: flex;
  height: 1.25rem;
  align-items: baseline;
  gap: 8px;
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  white-space: nowrap;
}
.source span {
  flex: none;
}
.source .value {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--foreground);
  text-overflow: ellipsis;
}
.source code {
  font-size: 0.71875rem;
}
.bar-row {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 18px;
}
.bar-row .pt-cells {
  height: 14px;
  flex: 1;
}
.bar-percent {
  min-width: 42px;
  font-size: 1rem;
  text-align: right;
}
.op-foot {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 16px;
  margin-top: 16px;
}
.stats {
  display: flex;
  min-width: 0;
  flex-wrap: wrap;
  gap: 8px 28px;
  margin: 0;
}
.stats dt {
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.stats dd {
  min-width: 72px;
  margin: 1px 0 0;
  font-size: 1rem;
  white-space: nowrap;
}
.hint {
  margin-top: 14px;
}
@keyframes op-fade-in {
  from {
    opacity: 0;
  }
}
@media (prefers-reduced-motion: reduce) {
  .op-stage {
    animation: none;
  }
}
</style>
