<script setup lang="ts">
import { computed } from 'vue';

/**
 * Drive map in the manner of the old Windows defragmenter: a fixed grid of blocks where every
 * block stands for the same amount of space. Order is by kind, not by position on the disk.
 */
const props = withDefaults(
  defineProps<{
    total: number;
    used: number;
    /** Part of `used` that can be freed. Drawn in amber right after the blocks that stay. */
    reclaimable?: number;
    columns?: number;
    rows?: number;
    label: string;
  }>(),
  { reclaimable: 0, columns: 60, rows: 4 }
);

const count = computed(() => props.columns * props.rows);

const cells = computed(() => {
  const total = Math.max(0, props.total);
  if (!total) return Array.from({ length: count.value }, () => 'free' as const);
  const used = Math.min(count.value, Math.round((props.used / total) * count.value));
  // Anything found shows as at least one block, even when it is smaller than a block.
  const amber = props.reclaimable > 0
    ? Math.min(used, Math.max(1, Math.round((props.reclaimable / total) * count.value)))
    : 0;
  return Array.from({ length: count.value }, (_, i) =>
    i < used - amber ? 'used' : i < used ? 'reclaim' : 'free'
  );
});
</script>

<template>
  <div class="block-map" role="img" :aria-label="label" :style="{ '--columns': columns }">
    <span v-for="(kind, index) in cells" :key="index" :data-kind="kind" />
  </div>
</template>

<style scoped>
.block-map {
  display: grid;
  grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
  gap: 2px;
}
.block-map span {
  height: 14px;
  background: var(--cell-empty);
  transition: background-color 260ms ease;
}
.block-map span[data-kind='used'] {
  background: var(--primary);
}
.block-map span[data-kind='reclaim'] {
  background: var(--reclaim);
}
@media (prefers-reduced-motion: reduce) {
  .block-map span {
    transition: none;
  }
}
</style>
