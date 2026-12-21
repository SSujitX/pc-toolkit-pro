<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { ArrowRight, Paintbrush } from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtBlockMap from '@/components/custom/pt-block-map.vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import PtOperationWorkspace from '@/components/custom/pt-operation-workspace.vue';
import { formatBytes } from '@/lib/utils/format';
import type { CleanerPreset } from '@/lib/models/actions';
import { PAGE_IDS } from '@/lib/models/application-shell';
import { useAppStore } from '@/stores/app-store';
import { useCleanerStore } from '@/stores/cleaner-store';
import { useDeepCleanerStore } from '@/stores/deep-cleaner-store';
import { useMonitorStore } from '@/stores/monitor-store';

const { t, te } = useI18n();
const app = useAppStore();
const store = useCleanerStore();
const deep = useDeepCleanerStore();
const monitor = useMonitorStore();
const confirmOpen = ref(false);
const pendingPreset = ref<CleanerPreset | null>(null);
const nowMs = ref(Date.now());
let elapsedTimer: number | null = null;

const presets = ['tempPrefetchRecycle', 'recycleOnly', 'diskCleanup'] as const;

/* Drive map: the shell already polls the snapshot, so the map is live without extra work. */
const MAP_COLUMNS = 60;
const MAP_ROWS = 4;
const diskTotal = computed(() => monitor.snapshot?.diskTotal ?? 0);
const diskUsed = computed(() => monitor.snapshot?.diskUsed ?? 0);
const diskFree = computed(() => Math.max(0, diskTotal.value - diskUsed.value));
const blockBytes = computed(() => diskTotal.value / (MAP_COLUMNS * MAP_ROWS));
/** Known only after a Deep Cleanup scan in this session. */
const reclaimable = computed(() => (deep.hasScanned ? deep.foundBytes : 0));

const isBusy = computed(() => store.loading);
const progressPct = computed(() => {
  if (!store.progress?.total) return 0;
  // `current` is the step that is running, so its own share is not done yet.
  return Math.round((Math.max(0, store.progress.current - 0.5) / store.progress.total) * 100);
});
/** Core reports the running step by its type name, for example `TempFiles`. */
const stepText = computed(() => {
  const name = store.progress?.message ?? '';
  const key = `cleaner.steps.${name.charAt(0).toLowerCase()}${name.slice(1)}`;
  return name && te(key) ? t(key) : t('cleaner.steps.preparing');
});
const stats = computed(() => [
  { label: t('common.elapsed'), value: t('common.elapsedSeconds', { count: elapsedSec.value }) },
]);

const resultText = computed(() => {
  const result = store.result;
  if (!result) return '';
  if (store.resultPreset === 'diskCleanup') return t('cleaner.resultOpened');
  if (!result.filesRemoved && !result.freedBytes) return t('cleaner.resultNothing');
  return t('cleaner.result', { bytes: formatBytes(result.freedBytes), count: result.filesRemoved.toLocaleString() }, result.filesRemoved);
});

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

onUnmounted(() => {
  if (elapsedTimer != null) window.clearInterval(elapsedTimer);
});

function requestRun(preset: CleanerPreset) {
  // Opening the Windows tool deletes nothing by itself, so there is nothing to confirm.
  if (preset === 'diskCleanup') {
    void store.runPreset(preset);
    return;
  }
  pendingPreset.value = preset;
  confirmOpen.value = true;
}

function confirmRun() {
  const preset = pendingPreset.value;
  if (preset) void store.runPreset(preset);
}
</script>

<template>
  <PtPageShell :title="t('cleaner.title')" content-mode="workspace">
    <PtOperationWorkspace
      v-if="isBusy"
      :status="t('cleaner.cleaning')"
      :title="t('cleaner.cleaning')"
      :source-value="stepText"
      :progress="progressPct"
      :stats="stats"
      :hint="t('cleaner.cancelHint')"
      :icon="Paintbrush"
      :cancel-label="t('common.cancel')"
      @cancel="store.cancel()"
    />

    <div v-else class="cleaner">
      <section class="drive pt-panel">
        <header>
          <h2 class="pt-section-title">{{ t('cleaner.map.title') }}</h2>
          <p class="pt-figure">
            {{ t('cleaner.map.free', { free: formatBytes(diskFree), total: formatBytes(diskTotal) }) }}
          </p>
        </header>
        <PtBlockMap
          :total="diskTotal"
          :used="diskUsed"
          :reclaimable="reclaimable"
          :columns="MAP_COLUMNS"
          :rows="MAP_ROWS"
          :label="t('cleaner.map.label', { used: formatBytes(diskUsed), total: formatBytes(diskTotal) })"
        />
        <footer>
          <span class="key" data-kind="used">{{ t('cleaner.map.used', { size: formatBytes(diskUsed) }) }}</span>
          <span v-if="reclaimable" class="key" data-kind="reclaim">
            {{ t('cleaner.map.reclaimable', { size: formatBytes(reclaimable) }) }}
          </span>
          <span class="key" data-kind="free">{{ t('cleaner.map.freeKey', { size: formatBytes(diskFree) }) }}</span>
          <span v-if="diskTotal" class="scale">{{ t('cleaner.map.scale', { size: formatBytes(blockBytes) }) }}</span>
        </footer>
      </section>

      <p v-if="store.result" class="pt-notice" data-tone="success" role="status">{{ resultText }}</p>

      <section class="pt-panel">
        <div v-for="preset in presets" :key="preset" class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t(`cleaner.${preset}.title`) }}</strong>
            <small>{{ t(`cleaner.${preset}.body`) }}</small>
          </div>
          <button
            type="button"
            class="pt-btn run"
            :class="{ 'pt-btn-primary': preset === 'tempPrefetchRecycle' }"
            @click="requestRun(preset)"
          >
            {{ t(`cleaner.${preset}.run`) }}
          </button>
        </div>
      </section>

      <button type="button" class="deep-link" @click="app.navigate(PAGE_IDS.deepCleaner)">
        <span>{{ t('cleaner.deepLink') }}</span>
        <strong>{{ t('cleaner.openDeepCleaner') }}<ArrowRight :size="15" :stroke-width="2" aria-hidden="true" /></strong>
      </button>
    </div>

    <PtConfirmDialog
      v-model:open="confirmOpen"
      :title="pendingPreset ? t(`cleaner.${pendingPreset}.confirmTitle`) : ''"
      :message="pendingPreset ? t(`cleaner.${pendingPreset}.confirm`) : ''"
      :confirm-text="pendingPreset ? t(`cleaner.${pendingPreset}.run`) : ''"
      destructive
      @confirm="confirmRun"
    />
  </PtPageShell>
</template>

<style scoped>
.cleaner {
  display: flex;
  flex: none;
  flex-direction: column;
  gap: 14px;
}
.drive {
  padding: 14px;
}
.drive header {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 4px 16px;
  margin-bottom: 12px;
}
.drive header p {
  margin: 0;
  font-size: 1.125rem;
}
.drive footer {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 18px;
  margin-top: 10px;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
}
.key {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.key::before {
  content: '';
  width: 10px;
  height: 10px;
  background: var(--cell-empty);
}
.key[data-kind='used']::before {
  background: var(--primary);
}
.key[data-kind='reclaim']::before {
  background: var(--reclaim);
}
.scale {
  margin-left: auto;
}
.pt-row {
  min-height: 60px;
}
.run {
  min-width: 84px;
}
.deep-link {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 6px 16px;
  padding: 2px 14px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--muted-foreground);
  font: inherit;
  font-size: 0.8125rem;
  text-align: left;
  cursor: pointer;
}
.deep-link strong {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--primary);
  font-weight: 600;
}
.deep-link:hover strong {
  text-decoration: underline;
  text-underline-offset: 2px;
}
</style>
