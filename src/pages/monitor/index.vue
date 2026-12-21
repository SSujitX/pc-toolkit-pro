<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue';
import { useI18n } from 'vue-i18n';
import { QUICK_ACTION_ICONS } from '@/components/icons/shell-icons';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import { QUICK_ACTION_GROUPS } from '@/lib/models/actions';
import { formatBytes } from '@/lib/utils/format';
import { useMonitorStore } from '@/stores/monitor-store';

const { t } = useI18n();
const store = useMonitorStore();
const snap = computed(() => store.snapshot);

interface MeterRow {
  id: 'cpu' | 'memory' | 'disk' | 'gpu';
  percent: number | null;
  detail: string;
}

const meters = computed<MeterRow[]>(() => {
  const s = snap.value;
  const amount = (used: number, total: number) =>
    t('monitor.usedOf', { used: formatBytes(used), total: formatBytes(total) });
  return [
    { id: 'cpu', percent: s?.cpu ?? 0, detail: '' },
    { id: 'memory', percent: s?.memoryPercent ?? 0, detail: s ? amount(s.memoryUsed, s.memoryTotal) : '' },
    { id: 'disk', percent: s?.diskPercent ?? 0, detail: s ? amount(s.diskUsed, s.diskTotal) : '' },
    s?.gpuAvailable
      ? { id: 'gpu', percent: s.gpuUtilization ?? 0, detail: '' }
      : { id: 'gpu', percent: null, detail: s ? t('monitor.gpuUnavailable') : '' },
  ];
});

// The shell holds the same poll for the titlebar; acquire/release never stops it for others.
onMounted(() => store.acquirePolling());
onUnmounted(() => store.releasePolling());
</script>

<template>
  <PtPageShell :title="t('monitor.title')">
    <section class="meters pt-panel">
      <div v-for="row in meters" :key="row.id" class="meter">
        <span class="meter-name">{{ t(`monitor.${row.id}`) }}</span>
        <template v-if="row.percent !== null">
          <span
            class="pt-cells"
            role="meter"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="Math.round(row.percent)"
            :aria-label="t(`monitor.${row.id}`)"
          >
            <span class="fill" :style="{ '--value': row.percent }" />
          </span>
          <strong class="pt-figure">{{ Math.round(row.percent) }}%</strong>
          <span class="meter-detail">{{ row.detail }}</span>
        </template>
        <span v-else class="meter-none">{{ row.detail }}</span>
      </div>
    </section>

    <div class="tools">
      <section v-for="group in QUICK_ACTION_GROUPS" :key="group.id" :data-group="group.id">
        <h2 class="pt-section-title">{{ t(`monitor.actionGroups.${group.id}`) }}</h2>
        <ul>
          <li v-for="id in group.actions" :key="id">
            <button type="button" class="tool" @click="store.openAction(id)">
              <component :is="QUICK_ACTION_ICONS[id]" :size="15" :stroke-width="1.75" aria-hidden="true" />
              {{ t(`actions.${id}`) }}
            </button>
          </li>
        </ul>
      </section>
    </div>
  </PtPageShell>
</template>

<style scoped>
.meters {
  flex: none;
  padding: 6px 14px;
}
.meter {
  display: grid;
  min-height: 38px;
  grid-template-columns: 84px minmax(0, 1fr) 52px 170px;
  align-items: center;
  gap: 14px;
  font-size: 0.8125rem;
}
.meter .pt-cells {
  height: 14px;
}
.meter strong {
  font-size: 1.0625rem;
  text-align: right;
}
.meter-detail,
.meter-none {
  color: var(--muted-foreground);
  font-variant-numeric: tabular-nums;
}
.meter-none {
  grid-column: 2 / -1;
}
/* Windows' own tools read as an index: the first group is long, so it takes two columns. */
.tools {
  display: grid;
  grid-template-columns: 2fr 1fr 1fr 1fr;
  gap: 18px 8px;
  padding-top: 8px;
}
.tools h2 {
  padding: 0 6px 6px;
}
.tools ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.tools [data-group='windowsTools'] ul {
  columns: 2;
  column-gap: 8px;
}
.tool {
  display: flex;
  width: 100%;
  min-height: 32px;
  align-items: center;
  gap: 9px;
  padding: 0 6px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--foreground);
  font: inherit;
  font-size: 0.8125rem;
  text-align: left;
  cursor: pointer;
}
.tool svg {
  flex: none;
  color: var(--muted-foreground);
}
.tool:hover {
  background: color-mix(in oklab, var(--primary) 10%, transparent);
  color: var(--primary);
}
.tool:hover svg {
  color: var(--primary);
}
@media (max-width: 1040px) {
  .tools {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .tools [data-group='windowsTools'] {
    grid-column: 1 / -1;
  }
  .tools [data-group='windowsTools'] ul {
    columns: 3;
  }
  .meter {
    grid-template-columns: 70px minmax(0, 1fr) 48px 160px;
  }
}
</style>
