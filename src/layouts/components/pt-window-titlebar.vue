<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { CircleArrowDown, Minus, Square, X } from '@lucide/vue';
import { ApplicationWindowService } from '@/lib/services/application-window-service';
import { formatBytes, formatUptime } from '@/lib/utils/format';
import { displayedMemoryPercent } from '@/lib/models/memory-cleaner';
import { useMemoryCleanerStore } from '@/stores/memory-cleaner-store';
import { useMonitorStore } from '@/stores/monitor-store';
import { useAppUpdateStore } from '@/stores/app-update-store';
import { APP_UPDATE_STATUS_IDS } from '@/lib/models/app-update';

const { t } = useI18n();
const monitor = useMonitorStore();
const memory = useMemoryCleanerStore();
const updates = useAppUpdateStore();

/** Titlebar update chip: present while a newer version is known, until it is installed. */
const updateChip = computed(() => {
  const version = updates.pendingVersion;
  if (!version) return null;
  const percent = updates.downloadPercent;
  switch (updates.status) {
    case APP_UPDATE_STATUS_IDS.downloading:
      return {
        title: t('updates.chipDownloading'),
        value: percent === null ? `v${version}` : `${Math.round(percent)}%`,
        percent: percent ?? 0,
      };
    case APP_UPDATE_STATUS_IDS.downloaded:
    case APP_UPDATE_STATUS_IDS.installing:
      return { title: t('updates.chipReady'), value: t('updates.chipInstall'), percent: null };
    case APP_UPDATE_STATUS_IDS.restartRequired:
    case APP_UPDATE_STATUS_IDS.restarting:
      return { title: t('updates.chipReady'), value: t('updates.chipRestart'), percent: null };
    default:
      return { title: t('updates.chipAvailable'), value: `v${version}`, percent: null };
  }
});

const uptimeLabel = computed(() => formatUptime(monitor.snapshot?.uptimeSeconds ?? 0));
const diskFree = computed(() =>
  monitor.snapshot?.diskTotal
    ? monitor.snapshot.diskTotal - (monitor.snapshot.diskUsed ?? 0)
    : 0
);
const diskPercent = computed(() => monitor.snapshot?.diskPercent ?? 0);
// Same GetPerformanceInfo physical load as the Memory page / tray / WMC / IObit.
const memoryPercent = computed(() =>
  displayedMemoryPercent(memory.stats, monitor.snapshot?.memoryPercent)
);
const memoryPercentLabel = computed(() => Math.round(memoryPercent.value));
const optimizing = computed(() => memory.loading);

async function minimize() {
  await ApplicationWindowService.minimize();
}
async function toggleMax() {
  await ApplicationWindowService.toggleMaximize();
}
async function close() {
  await ApplicationWindowService.closeOrHide();
}

/** Same path as the tray's Clean memory: uses the areas chosen on the Memory Cleaner page. */
async function optimizeFromGauge() {
  if (optimizing.value) return;
  await memory.requestOptimize('tray');
}
</script>

<template>
  <div class="titlebar" data-tauri-drag-region>
    <div class="chrome" data-tauri-drag-region="false">
      <button
        v-if="updateChip"
        type="button"
        class="update-chip"
        :class="{ unread: updates.noticeUnread }"
        :title="t('updates.chipHint', { version: updates.pendingVersion ?? '' })"
        :aria-label="t('updates.chipHint', { version: updates.pendingVersion ?? '' })"
        @click.stop="updates.openDialog()"
      >
        <CircleArrowDown :size="15" :stroke-width="2" aria-hidden="true" />
        <span class="update-text">
          {{ updateChip.title }} <strong>{{ updateChip.value }}</strong>
        </span>
        <span v-if="updateChip.percent !== null" class="update-track" aria-hidden="true">
          <span :style="{ width: `${updateChip.percent}%` }" />
        </span>
      </button>

      <p class="readout" :title="t('titlebar.uptimeHint')">
        <span>{{ t('titlebar.uptime') }}</span>
        <strong class="pt-figure">{{ uptimeLabel }}</strong>
      </p>

      <p class="readout disk" :title="t('titlebar.diskHint', { percent: Math.round(diskPercent) })">
        <span>{{ t('titlebar.systemDisk') }}</span>
        <span class="pt-cells" aria-hidden="true">
          <span class="fill" :style="{ '--value': Math.min(100, Math.max(0, diskPercent)) }" />
        </span>
        <strong class="pt-figure">{{ t('titlebar.diskAvailable', { size: formatBytes(diskFree) }) }}</strong>
      </p>

      <button
        type="button"
        class="memory-circle"
        :class="{ busy: optimizing }"
        :title="
          optimizing
            ? t('memoryCleaner.optimizing')
            : t('titlebar.optimizeMemory', { percent: memoryPercentLabel })
        "
        :style="{ '--mem': memoryPercent }"
        :disabled="optimizing"
        :aria-busy="optimizing"
        :aria-label="t('titlebar.optimizeMemory', { percent: memoryPercentLabel })"
        @click.stop="optimizeFromGauge"
      >
        <span class="memory-circle-value pt-figure">{{ memoryPercentLabel }}%</span>
      </button>
    </div>

    <div class="controls" data-tauri-drag-region="false">
      <button type="button" class="ctrl" :aria-label="t('titlebar.minimize')" @click.stop="minimize">
        <Minus :size="15" :stroke-width="1.75" />
      </button>
      <button type="button" class="ctrl" :aria-label="t('titlebar.maximize')" @click.stop="toggleMax">
        <Square :size="12" :stroke-width="1.75" />
      </button>
      <button type="button" class="ctrl close" :aria-label="t('titlebar.close')" @click.stop="close">
        <X :size="16" :stroke-width="1.75" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.titlebar {
  position: absolute;
  inset: 0 0 auto 0;
  z-index: 40;
  display: flex;
  height: var(--layout-titlebar-height);
  align-items: flex-start;
  justify-content: flex-end;
}
.chrome {
  display: flex;
  height: 100%;
  align-items: center;
  gap: 18px;
  margin-right: 14px;
}
/* Live figures sit straight on the title bar: a label, a value, no box around them. */
.readout {
  display: flex;
  align-items: baseline;
  gap: 7px;
  margin: 0;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  white-space: nowrap;
}
.readout strong {
  color: var(--foreground);
  font-size: var(--text-body);
}
.readout .pt-cells {
  --cell: 4px;
  --cell-gap: 1px;
  width: 80px;
  height: 9px;
}
.update-chip {
  position: relative;
  display: inline-flex;
  height: 28px;
  align-items: center;
  gap: 6px;
  overflow: hidden;
  padding: 0 10px;
  border: 0;
  border-radius: var(--radius-control);
  background: color-mix(in oklab, var(--primary) 12%, transparent);
  color: var(--primary-ink);
  font: inherit;
  font-size: var(--text-small);
  white-space: nowrap;
  cursor: pointer;
}
.update-chip:hover {
  background: color-mix(in oklab, var(--primary) 20%, transparent);
}
/* Unread: solid until the user opens the dialog once. */
.update-chip.unread {
  background: var(--primary);
  color: var(--primary-foreground);
}
.update-chip.unread:hover {
  background: color-mix(in oklab, var(--primary) 86%, black);
}
.update-track {
  position: absolute;
  inset: auto 0 0 0;
  height: 3px;
}
.update-track > span {
  display: block;
  height: 100%;
  background: currentColor;
}
/* Near the 1000px minimum window width (sidebar pinned) the readouts would run into the page
   edge; keep the update icon (its title still names it) and drop the uptime. */
@media (max-width: 1120px) {
  .update-chip {
    padding: 0 8px;
  }
  .update-text {
    display: none;
  }
}
@media (max-width: 760px) {
  .readout {
    display: none;
  }
}
/* Registered so the ring animates smoothly to the new percentage after a clean. */
@property --mem {
  syntax: '<number>';
  inherits: true;
  initial-value: 0;
}
.memory-circle {
  --mem: 0;
  position: relative;
  display: grid;
  width: 36px;
  height: 36px;
  flex: none;
  place-items: center;
  padding: 0;
  border: 0;
  border-radius: 50%;
  /* Starts at 12 o'clock, like the ring on the PC Care page. */
  background:
    radial-gradient(circle at center, var(--workspace) 0 64%, transparent 66%),
    conic-gradient(var(--data) calc(var(--mem) * 1%), var(--cell-empty) 0);
  color: var(--foreground);
  transition: --mem 900ms cubic-bezier(0.22, 1, 0.36, 1);
  cursor: pointer;
}
.memory-circle:hover:not(:disabled) {
  color: var(--primary-ink);
}
.memory-circle.busy {
  cursor: progress;
}
/* Rotating arc while cleaning (circular and continuous, like every busy spinner). */
.memory-circle.busy::after {
  content: '';
  position: absolute;
  inset: -4px;
  border-radius: 50%;
  background: conic-gradient(from 0deg, transparent 20deg, var(--primary) 330deg, transparent 331deg);
  -webkit-mask: radial-gradient(farthest-side, transparent calc(100% - 2.5px), #000 calc(100% - 2px));
  mask: radial-gradient(farthest-side, transparent calc(100% - 2.5px), #000 calc(100% - 2px));
  animation: pt-spin 0.8s linear infinite;
  pointer-events: none;
}
@media (prefers-reduced-motion: reduce) {
  .memory-circle {
    transition: none;
  }
  .memory-circle.busy::after {
    animation-duration: 1.8s;
  }
}
.memory-circle-value {
  font-size: var(--text-meta);
  line-height: 1;
}
.controls {
  display: flex;
  height: 100%;
  width: var(--window-controls-width);
  flex: none;
  align-items: stretch;
}
.ctrl {
  display: grid;
  width: 46px;
  height: 100%;
  place-items: center;
  border: 0;
  background: transparent;
  color: color-mix(in oklab, var(--foreground) 78%, transparent);
  cursor: pointer;
}
.ctrl:hover {
  background: color-mix(in oklab, var(--foreground) 9%, transparent);
  color: var(--foreground);
}
.ctrl.close:hover {
  background: var(--destructive);
  color: var(--destructive-foreground);
}
</style>
