<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { Check, Copy, Info, RefreshCw } from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtOperationWorkspace from '@/components/custom/pt-operation-workspace.vue';
import { formatBytes } from '@/lib/utils/format';
import { useSystemInfoStore } from '@/stores/system-info-store';

const { t } = useI18n();
const store = useSystemInfoStore();
const nowMs = ref(Date.now());
let elapsedTimer: number | null = null;

const isBusy = computed(() => store.loading);
const progressPct = computed(() =>
  store.progress?.total ? Math.round((store.progress.current / store.progress.total) * 100) : 0
);

const phaseLabel = computed(() => {
  switch (store.progress?.phase) {
    case 'hardware':
      return t('information.phaseHardware');
    case 'gpu':
      return t('information.phaseGpu');
    case 'assemble':
      return t('information.phaseAssemble');
    default:
      return t('information.phaseMetrics');
  }
});

const stats = computed(() => [
  { label: t('common.elapsed'), value: t('common.elapsedSeconds', { count: elapsedSec.value }) },
]);

/** The platform layer writes these when Windows reports nothing for a field. */
const MISSING = new Set(['', '-', 'unknown', 'n/a', 'none', 'unknown cpu', 'not reported by windows']);
function known(value: string | null | undefined): string {
  const text = (value ?? '').trim();
  return MISSING.has(text.toLowerCase()) ? '' : text;
}

interface Fact {
  label: string;
  value: string;
}
interface Sheet {
  id: string;
  title: string;
  lead: string;
  facts: Fact[];
}

/** One sheet per part. Fields Windows did not report are left out instead of printed as "Unknown". */
const sheets = computed<Sheet[]>(() => {
  const i = store.info;
  if (!i) return [];
  const fact = (key: string, value: string | null | undefined): Fact[] =>
    known(value) ? [{ label: t(`information.facts.${key}`), value: known(value) }] : [];
  const usage = (used: number, total: number, percent: number) =>
    t('information.usage', { used: formatBytes(used), total: formatBytes(total), percent: Math.round(percent) });
  // Displays arrive as "Name | Maker", with "Unknown" for a maker Windows does not know.
  const list = (values: string[], key: string): Fact[] =>
    values.map((v) => v.split(' | ').filter((part) => known(part)).join(', ')).filter(Boolean).map((value, n, all) => ({
      label: all.length > 1 ? t(`information.facts.${key}Nth`, { n: n + 1 }) : t(`information.facts.${key}`),
      value,
    }));

  const all: Sheet[] = [
    {
      id: 'system',
      title: t('information.sheets.system'),
      lead: [known(i.osEdition), known(i.osVersion)].filter(Boolean).join(' '),
      facts: [
        ...fact('build', i.osBuild),
        ...fact('experience', i.osExperience),
        ...fact('computer', i.hostname),
        ...fact('account', i.username),
        ...fact('model', i.systemModel),
        ...fact('uptime', i.uptime),
      ],
    },
    {
      id: 'processor',
      title: t('information.sheets.processor'),
      lead: known(i.cpuName),
      facts: [
        ...(i.cpuCores
          ? [{ label: t('information.facts.cores'), value: t('information.coresValue', { cores: i.cpuCores, threads: i.cpuThreads }) }]
          : []),
        ...fact('speed', i.cpuFrequency),
        ...fact('cache', i.cpuCache),
        ...fact('socket', i.cpuSocket),
        { label: t('information.facts.load'), value: `${Math.round(i.cpuUsage)}%` },
      ],
    },
    {
      id: 'memory',
      title: t('information.sheets.memory'),
      lead: t('information.installed', { size: formatBytes(i.memoryTotal) }),
      facts: [
        { label: t('information.facts.inUse'), value: usage(i.memoryUsed, i.memoryTotal, i.memoryPercent) },
        ...fact('module', i.ramName),
        ...fact('type', i.ramType),
        ...fact('speed', i.ramSpeed),
        ...fact('slotsUsed', i.ramSlotsUsed),
        ...fact('maxMemory', i.maxMemoryCapacity),
      ],
    },
    {
      id: 'graphics',
      title: t('information.sheets.graphics'),
      lead: known(i.gpuName),
      facts: [
        ...(i.gpuUsage != null ? [{ label: t('information.facts.load'), value: `${Math.round(i.gpuUsage)}%` }] : []),
        ...(i.gpuMemoryTotal
          ? [{
              label: t('information.facts.videoMemory'),
              value: t('monitor.usedOf', { used: formatBytes(i.gpuMemoryUsed ?? 0), total: formatBytes(i.gpuMemoryTotal) }),
            }]
          : []),
        ...(i.gpuTemperature != null
          ? [{ label: t('information.facts.temperature'), value: `${Math.round(i.gpuTemperature)} °C` }]
          : []),
        ...list(i.monitors, 'display'),
      ],
    },
    {
      id: 'storage',
      title: t('information.sheets.storage'),
      lead: known(i.diskDevice),
      facts: [
        ...fact('type', i.diskType),
        { label: t('information.facts.systemDisk'), value: usage(i.diskUsed, i.diskTotal, i.diskPercent) },
        { label: t('information.facts.free'), value: formatBytes(i.diskFree) },
        ...list(i.storageDevices, 'drive'),
      ],
    },
    {
      id: 'motherboard',
      title: t('information.sheets.motherboard'),
      lead: known(i.motherboardProduct),
      facts: [
        ...fact('maker', i.motherboardManufacturer),
        ...fact('revision', i.motherboardVersion),
        ...fact('chipset', i.chipset),
        ...fact('bios', [known(i.biosVersion), known(i.biosManufacturer)].filter(Boolean).join(', ')),
        ...fact('biosDate', i.biosDate),
        ...fact('memorySlots', i.memorySlotsTotal),
      ],
    },
    {
      id: 'power',
      title: t('information.sheets.power'),
      lead: known(i.powerSupplyName),
      facts: [
        ...fact('powerPlan', i.powerPlan),
        ...fact('acLine', i.acLineStatus),
        ...list(i.batteries, 'battery'),
      ],
    },
  ];
  return all.filter((sheet) => sheet.lead || sheet.facts.length);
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

onMounted(() => {
  void store.load();
});

onUnmounted(() => {
  if (elapsedTimer != null) window.clearInterval(elapsedTimer);
});
</script>

<template>
  <PtPageShell :title="t('information.title')" content-mode="workspace">
    <template #actions>
      <button type="button" class="pt-btn" :disabled="store.loading" @click="store.load()">
        <RefreshCw :size="14" :stroke-width="2" aria-hidden="true" />
        {{ t('common.refresh') }}
      </button>
      <button type="button" class="pt-btn" :disabled="!store.info || store.loading" @click="store.copy()">
        <component :is="store.copied ? Check : Copy" :size="14" :stroke-width="2" aria-hidden="true" />
        {{ store.copied ? t('information.reportCopied') : t('information.copyReport') }}
      </button>
    </template>

    <PtOperationWorkspace
      v-if="isBusy"
      :status="t('information.loadingTitle')"
      :title="t('information.loadingTitle')"
      :source-value="phaseLabel"
      :progress="progressPct"
      :stats="stats"
      :icon="Info"
      :cancellable="false"
    />

    <div v-else-if="store.info" class="report pt-panel">
      <section v-for="sheet in sheets" :key="sheet.id" class="sheet">
        <h2 class="pt-section-title">{{ sheet.title }}</h2>
        <div>
          <p v-if="sheet.lead" class="lead">{{ sheet.lead }}</p>
          <dl v-if="sheet.facts.length">
            <div v-for="(fact, index) in sheet.facts" :key="index">
              <dt>{{ fact.label }}</dt>
              <dd>{{ fact.value }}</dd>
            </div>
          </dl>
        </div>
      </section>
    </div>

    <div v-else class="empty">
      <h2 class="pt-section-title">{{ t('information.loadFailed') }}</h2>
      <p class="pt-note">{{ t('information.loadFailedBody') }}</p>
      <code v-if="store.error">{{ store.error }}</code>
      <button type="button" class="pt-btn" @click="store.load()">{{ t('information.tryAgain') }}</button>
    </div>
  </PtPageShell>
</template>

<style scoped>
/* A spec sheet: part name in the margin, its data beside it. */
.report {
  min-height: 0;
  overflow: auto;
  user-select: text;
}
.sheet {
  display: grid;
  grid-template-columns: 132px minmax(0, 1fr);
  gap: 20px;
  padding: 14px 18px 16px;
}
.sheet + .sheet {
  border-top: 1px solid var(--border);
}
.sheet h2 {
  color: var(--muted-foreground);
}
.lead {
  margin: 0 0 8px;
  font-size: 0.9375rem;
  font-weight: 600;
  line-height: 1.3;
}
dl {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 5px 28px;
  margin: 0;
}
dl > div {
  display: grid;
  grid-template-columns: 116px minmax(0, 1fr);
  gap: 10px;
  font-size: 0.8125rem;
  line-height: 1.45;
}
dt {
  color: var(--muted-foreground);
}
dd {
  margin: 0;
  overflow-wrap: anywhere;
}
.empty {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
  max-width: 60ch;
}
.empty code {
  color: var(--muted-foreground);
  font-size: 0.75rem;
  user-select: text;
}
@media (max-width: 1040px) {
  dl {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
