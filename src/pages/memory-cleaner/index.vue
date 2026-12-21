<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { MemoryStick } from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtOperationWorkspace from '@/components/custom/pt-operation-workspace.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import { MEMORY_AREA_IDS, type MemoryAreaId } from '@/lib/models/memory-cleaner';
import { formatBytes } from '@/lib/utils/format';
import { useMemoryCleanerStore } from '@/stores/memory-cleaner-store';

const { t } = useI18n();
const store = useMemoryCleanerStore();
const nowMs = ref(Date.now());
let elapsedTimer: number | null = null;

const isBusy = computed(() => store.loading);
const progressPct = computed(() => {
  if (!store.progress?.total) return 0;
  return Math.round((store.progress.current / store.progress.total) * 100);
});
const sourceValue = computed(() => {
  const area = store.progress?.area;
  if (area) return t(`memoryCleaner.areas.${area}`);
  return t('memoryCleaner.preparing');
});
const statsRows = computed(() => [
  { label: t('common.elapsed'), value: t('common.elapsedSeconds', { count: elapsedSec.value }) },
]);

const meters = computed(() => {
  const s = store.stats;
  return [
    {
      id: 'physical',
      percent: s?.physicalLoadPercent ?? 0,
      used: s?.physicalUsed ?? 0,
      free: s?.physicalAvail ?? 0,
    },
    {
      id: 'virtual',
      percent: s?.virtualLoadPercent ?? 0,
      used: s?.virtualUsed ?? 0,
      free: s?.virtualAvail ?? 0,
    },
  ];
});
const selectedCount = computed(() => store.selectedAreas.length);
const thresholdLabel = computed(() => {
  const percent = store.settings.autoFreeBelowPercent;
  return percent === 0 ? t('memoryCleaner.autoOff') : t('memoryCleaner.autoBelow', { percent });
});
function intervalLabel(minutes: number): string {
  if (minutes <= 0) return t('memoryCleaner.autoOff');
  if (minutes < 60) return t('memoryCleaner.everyMinutes', { count: minutes });
  const hours = minutes / 60;
  return t('memoryCleaner.everyHours', { count: Number.isInteger(hours) ? hours : hours.toFixed(1) }, hours);
}
const intervalOptions = computed(() =>
  store.intervalSteps.map((step) => ({ value: step, label: intervalLabel(step) }))
);

/** Areas that were not cleaned, one line per reason; the cleaned ones need no list. */
const notCleaned = computed(() => {
  const byReason = new Map<string, string[]>();
  for (const area of store.result?.areas ?? []) {
    if (area.status === 'ok') continue;
    const reason = areaDetail(area.status, area.detail);
    byReason.set(reason, [...(byReason.get(reason) ?? []), t(`memoryCleaner.areas.${area.id}`)]);
  }
  return [...byReason].map(([reason, areas]) => ({ reason, areas: areas.join(', ') }));
});
const cleanedCount = computed(() => (store.result?.areas ?? []).filter((area) => area.status === 'ok').length);

// Elapsed derives from the store's start timestamp, so it stays right after re-mounting mid-run.
const elapsedSec = computed(() =>
  store.busySince == null ? 0 : Math.max(0, Math.floor((nowMs.value - store.busySince) / 1000))
);
watch(
  isBusy,
  (busy) => {
    if (elapsedTimer != null) window.clearInterval(elapsedTimer);
    elapsedTimer = null;
    if (!busy) return;
    nowMs.value = Date.now();
    elapsedTimer = window.setInterval(() => {
      nowMs.value = Date.now();
    }, 1000);
  },
  { immediate: true }
);

// The shell holds the same poll for the titlebar; acquire/release never stops it for others.
let holdsStats = false;
onMounted(async () => {
  store.acquireStatsPolling();
  holdsStats = true;
  if (!store.settingsLoaded) await store.loadSettings();
  if (!store.elevationLoaded) await store.loadElevation();
});

onUnmounted(() => {
  if (holdsStats) store.releaseStatsPolling();
  holdsStats = false;
  if (elapsedTimer != null) window.clearInterval(elapsedTimer);
});

function toggleArea(id: MemoryAreaId) {
  store.setArea(id, !store.settings.areas[id]);
}

function selectRecommended() {
  const areas: Record<string, boolean> = {};
  for (const id of MEMORY_AREA_IDS) {
    areas[id] = id !== 'standbyListLowPriority';
  }
  store.setAreas(areas);
}

function clearAreas() {
  const areas: Record<string, boolean> = {};
  for (const id of MEMORY_AREA_IDS) {
    areas[id] = false;
  }
  store.setAreas(areas);
}

function areaDetail(status: string, detail?: string | null) {
  if (detail === 'skippedNeedAdmin') return t('memoryCleaner.outcome.skippedNeedAdmin');
  if (detail === 'skippedUnsupportedOs') return t('memoryCleaner.outcome.skippedUnsupportedOs');
  if (detail === 'cancelled') return t('memoryCleaner.outcome.cancelled');
  if (status === 'ok') return t('memoryCleaner.outcome.ok');
  if (status === 'failed') return t('memoryCleaner.outcome.failed');
  return t('memoryCleaner.outcome.skipped');
}
</script>

<template>
  <PtPageShell :title="t('memoryCleaner.title')" content-mode="workspace">
    <template #actions>
      <button
        type="button"
        class="pt-btn pt-btn-primary"
        :disabled="isBusy || selectedCount === 0"
        @click="store.requestOptimize('manual')"
      >
        {{ t('memoryCleaner.run') }}
      </button>
    </template>

    <PtOperationWorkspace
      v-if="isBusy"
      :status="t('memoryCleaner.optimizing')"
      :title="t('memoryCleaner.optimizing')"
      :source-value="sourceValue"
      :progress="progressPct"
      :stats="statsRows"
      :hint="t('memoryCleaner.cancelHint')"
      :icon="MemoryStick"
      :cancel-label="t('common.cancel')"
      @cancel="store.cancel()"
    />

    <div v-else class="memory">
      <section class="meters pt-panel">
        <div v-for="meter in meters" :key="meter.id" class="meter">
          <span class="meter-name">{{ t(`memoryCleaner.${meter.id}`) }}</span>
          <span
            class="pt-cells"
            role="meter"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="Math.round(meter.percent)"
            :aria-label="t(`memoryCleaner.${meter.id}`)"
          >
            <span class="fill" :style="{ '--value': meter.percent }" />
          </span>
          <strong class="pt-figure">{{ Math.round(meter.percent) }}%</strong>
          <span class="meter-detail">
            {{ t('memoryCleaner.usedFree', { used: formatBytes(meter.used), free: formatBytes(meter.free) }) }}
          </span>
        </div>
      </section>

      <section v-if="store.result" class="pt-notice result" data-tone="success" role="status">
        <div>
          <strong>{{
            t('memoryCleaner.result', { bytes: formatBytes(store.result.freedBytes), count: cleanedCount }, cleanedCount)
          }}</strong>
          <ul v-if="notCleaned.length">
            <li v-for="row in notCleaned" :key="row.reason">{{ row.reason }}: {{ row.areas }}</li>
          </ul>
        </div>
      </section>

      <div class="columns">
        <section>
          <header class="column-head">
            <h2 class="pt-section-title">{{ t('memoryCleaner.areasTitle') }}</h2>
            <span class="column-actions">
              <button type="button" class="pt-link" @click="selectRecommended">
                {{ t('memoryCleaner.selectRecommended') }}
              </button>
              <button type="button" class="pt-link" @click="clearAreas">
                {{ t('memoryCleaner.clearAreas') }}
              </button>
            </span>
          </header>
          <div class="pt-panel areas">
            <label v-for="id in MEMORY_AREA_IDS" :key="id" class="area">
              <input type="checkbox" :checked="!!store.settings.areas[id]" @change="toggleArea(id)" />
              <span>
                <strong>{{ t(`memoryCleaner.areas.${id}`) }}</strong>
                <small>{{ t(`memoryCleaner.areaNotes.${id}`) }}</small>
              </span>
            </label>
          </div>
          <p v-if="!store.isElevated" class="pt-note admin">
            {{ t('memoryCleaner.adminNote') }}
            <button
              type="button"
              class="pt-link"
              :disabled="store.restartingElevated"
              @click="store.restartAsAdministrator()"
            >
              {{ t('memoryCleaner.elevateConfirm') }}
            </button>
          </p>
        </section>

        <section>
          <header class="column-head">
            <h2 class="pt-section-title">{{ t('memoryCleaner.autoTitle') }}</h2>
          </header>
          <div class="pt-panel auto">
            <div class="auto-row">
              <span>{{ t('memoryCleaner.autoInterval') }}</span>
              <PtSoftSelect
                class="interval"
                :model-value="store.settings.autoIntervalMinutes"
                :options="intervalOptions"
                :aria-label="t('memoryCleaner.autoInterval')"
                @update:model-value="store.setAutoIntervalMinutes(Number($event))"
              />
            </div>
            <label class="auto-row threshold">
              <span>{{ t('memoryCleaner.autoThreshold') }}</span>
              <strong>{{ thresholdLabel }}</strong>
              <input
                type="range"
                min="0"
                max="100"
                step="1"
                :value="store.settings.autoFreeBelowPercent"
                @input="store.setAutoFreeBelowPercent(Number(($event.target as HTMLInputElement).value))"
              />
            </label>
            <p class="pt-note">{{ t('memoryCleaner.autoBody') }}</p>
          </div>
        </section>
      </div>
    </div>
  </PtPageShell>
</template>

<style scoped>
.memory {
  display: flex;
  flex: none;
  flex-direction: column;
  gap: 14px;
}
.meters {
  flex: none;
  padding: 6px 14px;
}
.meter {
  display: grid;
  min-height: 42px;
  grid-template-columns: 112px minmax(0, 1fr) 52px 210px;
  align-items: center;
  gap: 14px;
  font-size: 0.8125rem;
}
.meter .pt-cells {
  height: 16px;
}
.meter strong {
  font-size: 1.1875rem;
  text-align: right;
}
.meter-detail {
  color: var(--muted-foreground);
  font-variant-numeric: tabular-nums;
}
.result {
  flex: none;
}
.result strong {
  font-weight: 600;
}
.result ul {
  margin: 4px 0 0;
  padding: 0;
  color: var(--muted-foreground);
  list-style: none;
}
.columns {
  display: grid;
  grid-template-columns: minmax(0, 3fr) minmax(280px, 2fr);
  align-items: start;
  gap: 14px 20px;
}
.column-head {
  display: flex;
  min-height: 26px;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 6px;
}
.column-actions {
  display: flex;
  gap: 14px;
}
.areas {
  padding: 4px 0;
}
.area {
  display: flex;
  min-height: 44px;
  align-items: center;
  gap: 12px;
  padding: 4px 14px;
  cursor: pointer;
}
.area:hover {
  background: var(--surface-soft);
}
.area strong {
  display: block;
  font-size: 0.8125rem;
  font-weight: 600;
}
.area small {
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.admin {
  margin-top: 8px;
}
.auto {
  padding: 12px 14px 14px;
}
.auto-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  font-size: 0.8125rem;
}
.interval {
  width: 150px;
  flex: none;
}
.threshold {
  flex-wrap: wrap;
  margin-top: 14px;
}
.threshold strong {
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}
.threshold input {
  width: 100%;
  margin: 0;
  accent-color: var(--primary);
  cursor: pointer;
}
.auto .pt-note {
  margin-top: 10px;
}
@media (max-width: 1040px) {
  .meter {
    grid-template-columns: 100px minmax(0, 1fr) 48px 190px;
  }
}
@media (max-width: 860px) {
  .columns {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
