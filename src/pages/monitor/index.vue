<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue';
import { useI18n } from 'vue-i18n';
import { QUICK_ACTION_ICONS } from '@/components/icons/shell-icons';
import PtDial from '@/components/custom/pt-dial.vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import { QUICK_ACTION_GROUPS } from '@/lib/models/actions';
import { gaugeSegments } from '@/lib/utils/dial';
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
      ? {
          id: 'gpu',
          percent: s.gpuUtilization ?? 0,
          detail: s.gpuMemoryTotal ? amount(s.gpuMemoryUsed ?? 0, s.gpuMemoryTotal) : '',
        }
      : { id: 'gpu', percent: null, detail: s ? t('monitor.gpuUnavailable') : '' },
  ];
});

// The shell holds the same poll for the titlebar; acquire/release never stops it for others.
onMounted(() => store.acquirePolling());
onUnmounted(() => store.releasePolling());
</script>

<template>
  <PtPageShell :title="t('monitor.title')">
    <section class="meters">
      <div v-for="row in meters" :key="row.id" class="meter">
        <PtDial
          :segments="gaugeSegments(row.percent ?? 0)"
          :size="156"
          :thickness="11"
          :percent="row.percent ?? undefined"
          :label="t(`monitor.${row.id}`)"
        >
          <strong v-if="row.percent !== null" class="pt-dial-value">{{ Math.round(row.percent) }}%</strong>
          <strong v-else class="pt-dial-value none">-</strong>
        </PtDial>
        <h2>{{ t(`monitor.${row.id}`) }}</h2>
        <p>{{ row.detail }}</p>
      </div>
    </section>

    <div class="tools">
      <section v-for="group in QUICK_ACTION_GROUPS" :key="group.id" :data-group="group.id">
        <h2 class="pt-section-title">{{ t(`monitor.actionGroups.${group.id}`) }}</h2>
        <ul>
          <li v-for="id in group.actions" :key="id">
            <button type="button" class="tool" @click="store.openAction(id)">
              <component :is="QUICK_ACTION_ICONS[id]" :size="17" :stroke-width="1.7" aria-hidden="true" />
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
  display: grid;
  flex: none;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 16px;
  padding: 8px 0 20px;
}
.meter {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
}
.meter .pt-dial-value {
  font-size: var(--text-dial);
}
.meter .none {
  color: var(--muted-foreground);
}
.meter h2 {
  margin: 12px 0 0;
  font-size: var(--text-section);
}
.meter p {
  min-height: 20px;
  margin: 2px 0 0;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
}
/* Windows' own tools read as an index: the first group is long, so it takes two columns. */
.tools {
  display: grid;
  grid-template-columns: 2fr 1fr 1fr 1fr;
  gap: 20px 8px;
  padding-top: 24px;
  border-top: 1px solid var(--border);
}
.tools h2 {
  padding: 0 0 8px;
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
  min-height: 34px;
  align-items: center;
  gap: 10px;
  margin-left: -8px;
  padding: 0 8px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--foreground);
  font: inherit;
  font-size: var(--text-body);
  text-align: left;
  white-space: nowrap;
  cursor: pointer;
}
.tool svg {
  flex: none;
  color: var(--muted-foreground);
}
.tool:hover {
  background: color-mix(in oklab, var(--primary) 10%, transparent);
  color: var(--primary-ink);
}
.tool:hover svg {
  color: var(--primary-ink);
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
}
</style>
