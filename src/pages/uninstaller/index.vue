<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { Check, PackageX, Search } from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtOperationWorkspace from '@/components/custom/pt-operation-workspace.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import PtEmptyState from '@/components/custom/pt-empty-state.vue';
import PtUninstallConfirm from '@/pages/uninstaller/pt-uninstall-confirm.vue';
import PtLeftoverReview from '@/pages/uninstaller/pt-leftover-review.vue';
import PtUninstallSummary from '@/pages/uninstaller/pt-uninstall-summary.vue';
import PtUninstallProgressDialog from '@/pages/uninstaller/pt-uninstall-progress-dialog.vue';
import PtProgramIcon from '@/pages/uninstaller/pt-program-icon.vue';
import { formatBytes } from '@/lib/utils/format';
import { SettingsApi } from '@/lib/services/api-services';
import {
  PROGRAM_FILTERS,
  type InstalledProgram,
  type ProgramSort,
  type UninstallOptions,
} from '@/lib/models/uninstaller';
import { useUninstallerStore } from '@/stores/uninstaller-store';
import { useAppStore } from '@/stores/app-store';

const { t, locale } = useI18n();
const store = useUninstallerStore();
const app = useAppStore();

const confirmOpen = ref(false);
/** Programs the confirm dialog is about (a single row action or the current selection). */
const confirmTargets = ref<InstalledProgram[]>([]);

onMounted(() => {
  void store.ensureLoaded();
});

const sortOptions = computed(() =>
  (['name', 'size', 'date', 'publisher'] as ProgramSort[]).map((value) => ({
    value,
    label: t(`uninstaller.sort.${value}`),
  }))
);

const visibleAllSelected = computed(
  () =>
    store.visiblePrograms.length > 0 &&
    store.visiblePrograms.every((p) => store.selectedIdSet.has(p.id))
);

/** Initial program listing uses the page workspace; uninstall / scan / clean use the dialog. */
const showWorkspace = computed(() => store.operation === 'listing' && !store.loaded);
const showDialog = computed(() => store.busy && store.operation !== 'listing');

/* Live loading card: ticking clock + stage-weighted percent (registry 0–5, programs 5–90, Store 90–100). */
const nowMs = ref(Date.now());
let listingClock: number | null = null;
watch(
  showWorkspace,
  (visible) => {
    if (visible && listingClock === null) {
      listingClock = window.setInterval(() => (nowMs.value = Date.now()), 250);
    } else if (!visible && listingClock !== null) {
      window.clearInterval(listingClock);
      listingClock = null;
    }
  },
  { immediate: true }
);
onBeforeUnmount(() => {
  if (listingClock !== null) window.clearInterval(listingClock);
});

const listingPercent = computed(() => {
  const l = store.listing;
  if (!l) return 2;
  if (l.stage === 'registry') return 4;
  if (l.stage === 'desktop') return 5 + Math.round((l.total ? l.current / l.total : 0) * 85);
  if (l.stage === 'store') return 92;
  return 100;
});
const listingSourceLabel = computed(() =>
  t(`uninstaller.listing.stage.${store.listing?.stage ?? 'registry'}`)
);
const listingSourceValue = computed(() => {
  const l = store.listing;
  if (l?.stage === 'desktop' && l.name) return l.name;
  return t(`uninstaller.listing.detail.${l?.stage ?? 'registry'}`);
});
const listingStats = computed(() => {
  const l = store.listing;
  const secs = l ? Math.max(0, Math.floor((nowMs.value - l.startedAt) / 1000)) : 0;
  return [
    { label: t('uninstaller.listing.found'), value: String(l?.found ?? 0) },
    {
      label: t('uninstaller.listing.checked'),
      value: l && l.total ? `${l.current} / ${l.total}` : '0',
    },
    { label: t('common.elapsed'), value: t('common.elapsedSeconds', { count: secs }) },
  ];
});

function formatDate(iso: string | null): string {
  if (!iso) return '';
  try {
    return new Intl.DateTimeFormat(locale.value || undefined, { dateStyle: 'medium' }).format(
      new Date(`${iso}T00:00:00`)
    );
  } catch {
    return iso;
  }
}

function openConfirm(programs: InstalledProgram[]) {
  if (!programs.length || store.busy) return;
  confirmTargets.value = programs;
  confirmOpen.value = true;
}

function onConfirm(options: UninstallOptions) {
  void store.uninstall(
    confirmTargets.value.map((p) => p.id),
    options
  );
}

function onForce(programId: string) {
  void store.forceRemove(programId);
}

async function openBackups() {
  try {
    await SettingsApi.openAppDataFolder();
  } catch (error) {
    app.reportError(error);
  }
}

function onSort(value: string | number) {
  store.sort = String(value) as ProgramSort;
}
</script>

<template>
  <PtPageShell :title="t('uninstaller.title')" content-mode="workspace">
    <template v-if="store.view === 'list' && !showWorkspace" #actions>
      <button type="button" class="pt-btn" :disabled="store.busy" @click="store.load()">
        {{ t('uninstaller.refresh') }}
      </button>
    </template>

    <PtOperationWorkspace
      v-if="showWorkspace"
      :status="t('uninstaller.loadingTitle')"
      :title="t('uninstaller.loadingTitle')"
      :source-label="listingSourceLabel"
      :source-value="listingSourceValue"
      :progress="listingPercent"
      :stats="listingStats"
      :icon="PackageX"
      :cancellable="false"
    >
      <TransitionGroup v-if="store.listingFeed.length" tag="ul" name="feed" class="listing-feed">
        <li v-for="(item, index) in store.listingFeed" :key="item.id" :style="{ opacity: 1 - index * 0.14 }">
          <PtProgramIcon :name="item.name" :src="store.icons[item.id] ?? null" :size="20" />
          <span class="feed-name">{{ item.name }}</span>
          <Check v-if="index > 0" :size="13" :stroke-width="2.6" class="feed-ok" aria-hidden="true" />
          <span v-else class="pt-spinner feed-busy" aria-hidden="true" />
        </li>
      </TransitionGroup>
    </PtOperationWorkspace>

    <PtLeftoverReview
      v-else-if="store.view === 'leftovers'"
      :scans="store.scans"
      :forced="store.forced"
      :is-admin="store.isAdmin"
      :selected-count="store.selectedLeftovers.length"
      :selected-bytes="store.selectedLeftoverBytes"
      :needs-admin="store.selectedNeedsAdmin"
      @toggle="store.setLeftoverSelectedIn"
      @select-group="store.setGroupSelected"
      @clean="store.cleanSelected()"
      @skip="store.skipLeftovers()"
      @restart-admin="store.restartAsAdministrator()"
    />

    <PtUninstallSummary
      v-else-if="store.view === 'summary'"
      :reports="store.reports"
      :clean-result="store.cleanResult"
      :had-leftovers="store.scans.length > 0"
      :scanned-programs="store.scans.map((scan) => ({ id: scan.programId, name: scan.programName }))"
      @done="store.finish()"
      @open-backups="openBackups"
    />

    <div v-else class="programs">
      <div class="toolbar">
        <label class="pt-search-field">
          <Search :size="15" :stroke-width="2" aria-hidden="true" />
          <input
            v-model="store.query"
            type="search"
            :placeholder="t('uninstaller.searchPlaceholder')"
            :aria-label="t('uninstaller.searchPlaceholder')"
          />
        </label>
        <label class="sort">
          <span>{{ t('uninstaller.sortLabel') }}</span>
          <PtSoftSelect
            class="sort-select"
            :model-value="store.sort"
            :options="sortOptions"
            :aria-label="t('uninstaller.sortLabel')"
            @update:model-value="onSort"
          />
        </label>
      </div>

      <div class="toolbar">
        <nav class="pt-filters" role="tablist">
          <button
            v-for="filter in PROGRAM_FILTERS"
            :key="filter"
            type="button"
            role="tab"
            class="pt-filter"
            :aria-selected="store.filter === filter"
            @click="store.filter = filter"
          >
            {{ t(`uninstaller.filters.${filter}`) }}
            <span class="pt-filter-count">{{ store.filterCounts[filter] }}</span>
          </button>
        </nav>
        <label class="runtimes" :title="t('uninstaller.showRuntimesHint')">
          <input v-model="store.showRuntimes" type="checkbox" />
          {{ t('uninstaller.showRuntimes') }}
        </label>
      </div>

      <p v-if="store.storeUnavailable" class="pt-notice" data-tone="warning">
        {{ t('uninstaller.storeUnavailable') }}
      </p>

      <section v-if="store.removedElsewhere.length" class="removed">
        <h2>{{ t('uninstaller.removed.title', { count: store.removedElsewhere.length }, store.removedElsewhere.length) }}</h2>
        <ul>
          <li v-for="item in store.removedElsewhere.slice(0, 5)" :key="item.id">
            <span>
              <strong>{{ item.name }}</strong>
              <small>{{ [item.publisher, item.version].filter(Boolean).join(', ') }}</small>
            </span>
            <button type="button" class="pt-link" :disabled="store.busy" @click="onForce(item.id)">
              {{ t('uninstaller.removed.scan') }}
            </button>
            <button type="button" class="pt-link quiet" :disabled="store.busy" @click="store.dismissRemoved(item.id)">
              {{ t('uninstaller.removed.dismiss') }}
            </button>
          </li>
        </ul>
      </section>

      <div class="list pt-panel">
        <div class="list-head">
          <input
            type="checkbox"
            :checked="visibleAllSelected"
            :aria-label="t('uninstaller.selectAllVisible')"
            @change="store.setVisibleSelected(!visibleAllSelected)"
          />
          <span>{{ t('uninstaller.summary.total', { count: store.filterCounts.all, size: formatBytes(store.totalBytes) }, store.filterCounts.all) }}</span>
          <span class="date">{{ t('uninstaller.columns.installed') }}</span>
          <span class="size">{{ t('uninstaller.columns.size') }}</span>
          <span />
        </div>

        <ul v-if="store.visiblePrograms.length">
          <li
            v-for="program in store.visiblePrograms"
            :key="program.id"
            class="row"
            :data-selected="store.selectedIdSet.has(program.id)"
          >
            <input
              type="checkbox"
              :checked="store.selectedIdSet.has(program.id)"
              :aria-label="program.name"
              @change="store.toggleSelected(program.id)"
            />
            <div class="name-cell">
              <PtProgramIcon
                :name="program.name"
                :src="store.icons[program.id]"
                :plated="program.source === 'store'"
                :size="28"
              />
              <span class="name-copy">
                <span class="name-line">
                  <strong :title="program.name">{{ program.name }}</strong>
                  <span v-if="program.source === 'store'" class="pt-tag">{{ t('uninstaller.badges.store') }}</span>
                  <span v-if="program.isRuntime" class="pt-tag">{{ t('uninstaller.badges.runtime') }}</span>
                  <span
                    v-if="program.machineWide && !store.isAdmin"
                    class="pt-tag"
                    :title="t('uninstaller.badgeHints.admin')"
                  >{{ t('uninstaller.badges.admin') }}</span>
                </span>
                <small>{{ [program.publisher, program.version].filter(Boolean).join(', ') }}</small>
              </span>
            </div>
            <span class="date">{{ formatDate(program.installDate) }}</span>
            <span class="size">{{ program.sizeBytes ? formatBytes(program.sizeBytes) : '' }}</span>
            <button
              type="button"
              class="pt-btn pt-btn-small"
              :disabled="store.busy"
              :aria-label="t('uninstaller.uninstallName', { name: program.name })"
              @click="openConfirm([program])"
            >
              {{ t('uninstaller.uninstall') }}
            </button>
          </li>
        </ul>

        <PtEmptyState
          v-else-if="store.loaded"
          :title="t('uninstaller.emptyTitle')"
          :description="t('uninstaller.emptyBody')"
        />
      </div>

      <footer v-if="store.selectedIds.length" class="pt-action-bar">
        <span class="picked">
          {{
            store.selectedBytes
              ? t('uninstaller.selectedSummary', { count: store.selectedIds.length, size: formatBytes(store.selectedBytes) }, store.selectedIds.length)
              : t('uninstaller.selectedCount', { count: store.selectedIds.length }, store.selectedIds.length)
          }}
          <button type="button" class="pt-link" @click="store.clearSelection()">
            {{ t('uninstaller.clearSelection') }}
          </button>
        </span>
        <button
          type="button"
          class="pt-btn pt-btn-primary"
          :disabled="store.busy"
          @click="openConfirm(store.selectedPrograms)"
        >
          {{ t('uninstaller.uninstallSelected', { count: store.selectedIds.length }, store.selectedIds.length) }}
        </button>
      </footer>
    </div>

    <PtUninstallProgressDialog
      v-if="showDialog"
      :operation="store.operation"
      :progress="store.progress"
      :program="store.currentProgram"
      :icon-src="store.currentProgram ? (store.icons[store.currentProgram.id] ?? null) : null"
      :queue-index="store.queueIndex"
      :queue-total="store.queue.length"
      :restore-point-requested="store.restorePointRequested"
      :forced="store.forced"
      :areas-done="store.areasDone"
      :clean-log="store.cleanLog"
      :clean-total="store.cleanTotal"
      :clean-processed="store.cleanProcessed"
      :clean-issues="store.cleanIssues"
      @cancel="store.cancel()"
      @focus-uninstaller="store.focusUninstaller()"
    />

    <PtUninstallConfirm
      v-model:open="confirmOpen"
      :programs="confirmTargets"
      :icons="store.icons"
      :is-admin="store.isAdmin"
      @confirm="onConfirm"
      @force="onForce"
      @restart-admin="store.restartAsAdministrator()"
    />
  </PtPageShell>
</template>

<style scoped>
.listing-feed {
  display: flex;
  height: 172px;
  flex-direction: column;
  gap: 2px;
  width: min(440px, 100%);
  margin: 12px 0 0;
  padding: 8px 0 0;
  overflow: hidden;
  text-align: left;
  border-top: 1px solid var(--border);
  list-style: none;
}
.listing-feed li {
  display: flex;
  min-width: 0;
  min-height: 26px;
  align-items: center;
  gap: 10px;
  font-size: var(--text-body);
  transition: opacity 260ms ease;
}
.listing-feed li:first-child {
  font-weight: 600;
}
.feed-name {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.feed-ok {
  flex: none;
  color: var(--primary-ink);
}
.feed-busy {
  --spinner-size: 13px;
}
.feed-enter-active {
  transition:
    opacity 240ms ease,
    transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
}
.feed-enter-from {
  opacity: 0;
  transform: translateY(-8px);
}
.feed-move {
  transition: transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
}
.feed-leave-active {
  display: none;
}

.programs {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 10px;
  padding-bottom: 20px;
}
.toolbar {
  display: flex;
  flex: none;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 20px;
}
.sort,
.runtimes {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--muted-foreground);
  font-size: var(--text-body);
}
.sort-select {
  width: 140px;
}
.runtimes {
  cursor: pointer;
}
.removed {
  flex: none;
  padding: 10px 18px;
  border: 1px solid color-mix(in oklab, var(--reclaim) 45%, var(--border));
  border-radius: var(--radius-panel);
  background: color-mix(in oklab, var(--reclaim) 11%, var(--card));
  font-size: var(--text-body);
}
.removed h2 {
  margin: 0 0 4px;
  font-size: var(--text-section);
}
.removed ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.removed li {
  display: flex;
  min-height: 28px;
  align-items: center;
  gap: 16px;
}
.removed li > span {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.removed strong {
  font-weight: 600;
}
.removed small {
  margin-left: 8px;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.quiet {
  color: var(--muted-foreground);
}
.list {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
}
.list-head,
.row {
  display: grid;
  grid-template-columns: 18px minmax(0, 1fr) 104px 84px 88px;
  align-items: center;
  gap: 14px;
  padding: 0 18px;
}
.list-head {
  min-height: 34px;
  flex: none;
  border-bottom: 1px solid var(--border);
  color: var(--muted-foreground);
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
}
.list ul {
  min-height: 0;
  flex: 1;
  margin: 0;
  padding: 0;
  overflow: auto;
  list-style: none;
}
.row {
  min-height: var(--layout-result-row-height);
  border-bottom: 1px solid color-mix(in oklab, var(--border) 60%, transparent);
  font-size: var(--text-body);
}
.row:last-child {
  border-bottom: 0;
}
.row:hover {
  background: var(--surface-soft);
}
.row[data-selected='true'] {
  background: color-mix(in oklab, var(--primary) 8%, transparent);
}
.name-cell {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 12px;
}
.name-copy {
  min-width: 0;
}
.name-line {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
}
.name-line strong,
.name-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.name-line strong {
  font-weight: 600;
}
.name-copy small {
  display: block;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.date,
.size {
  font-variant-numeric: tabular-nums;
}
.row .date {
  color: var(--muted-foreground);
}
.size {
  text-align: right;
}
.row .size {
  font-weight: 600;
}
.picked {
  display: flex;
  align-items: center;
  gap: 14px;
  font-size: var(--text-body);
  font-variant-numeric: tabular-nums;
}
@media (max-width: 800px) {
  .list-head,
  .row {
    grid-template-columns: 18px minmax(0, 1fr) 84px 88px;
  }
  .date {
    display: none;
  }
}
</style>
