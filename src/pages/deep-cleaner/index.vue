<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { Layers } from '@lucide/vue';
import PtDialButton from '@/components/custom/pt-dial-button.vue';
import PtEmptyState from '@/components/custom/pt-empty-state.vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtOperationWorkspace from '@/components/custom/pt-operation-workspace.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import PtDeepCleanupConfirm from '@/pages/deep-cleaner/pt-deep-cleanup-confirm.vue';
import PtDeepCleanupResult from '@/pages/deep-cleaner/pt-deep-cleanup-result.vue';
import PtDeepCleanupDrives from '@/pages/deep-cleaner/pt-deep-cleanup-drives.vue';
import { formatBytes } from '@/lib/utils/format';
import {
  execReasonKey,
  groupBytes,
  groupCount,
  ruleDetail,
  ruleTitle,
  tagLabelKey,
  type DeepCleanupGroup,
  type DeepCleanupRule,
  type DeepCleanupRuleExecResult,
  type DeepCleanupSelectionMode,
} from '@/lib/models/deep-cleaner';
import { useDeepCleanerStore } from '@/stores/deep-cleaner-store';

const { t, locale } = useI18n();
const store = useDeepCleanerStore();
const confirmOpen = ref(false);
const nowMs = ref(Date.now());
const activeGroup = ref<DeepCleanupGroup>('system');
let elapsedTimer: number | null = null;

/** Listed before the first scan, so it is clear what the scan looks at. */
const COVERED_GROUPS: readonly DeepCleanupGroup[] = [
  'system',
  'application',
  'browser',
  'development',
  'projects',
  'ai',
];

/** One dial segment per area; pointing at an area lifts its segment. */
const pointed = ref<number | null>(null);
const coveredSegments = COVERED_GROUPS.map(() => 'ready' as const);

const isBusy = computed(() => store.loading);
const showResults = computed(
  () => store.hasScanned && !isBusy.value && (store.visibleRules.length > 0 || store.rules.length > 0)
);
const selectedCount = computed(() => store.selectedRules.length);
const selectedBytes = computed(() => store.selectedBytes);
const foundCount = computed(() => store.visibleRules.length);
const foundBytes = computed(() => store.foundBytes);

// Groups come from the scan (data-driven); a group shows only when it has findings.
const groupNav = computed(() =>
  store.groups.map((group) => ({
    id: group,
    label: t(`deepCleaner.groups.${group}`),
    count: groupCount(store.rules, group),
    selected: store.selectedRules.filter((r) => r.group === group).length,
    bytes: groupBytes(store.rules, group),
  })).filter((g) => g.count > 0)
);

const activeRules = computed(() =>
  store.visibleRules.filter((r) => r.group === activeGroup.value)
);

// Project discovery hit a safety limit: say so above the list.
const activeGroupLimited = computed(() =>
  activeRules.value.some((r) => r.reason === 'discoveryLimited')
);

const activeGroupMeta = computed(
  () => groupNav.value.find((g) => g.id === activeGroup.value) ?? groupNav.value[0] ?? null
);

const groupAllSelected = computed(
  () => activeRules.value.length > 0 && activeRules.value.every((r) => r.selected)
);

const progressPct = computed(() => {
  if (!isBusy.value) return 0;
  const p = store.progress;
  if (p?.total && p.total > 0) {
    return Math.min(100, Math.round((Math.max(0, p.current ?? 0) / p.total) * 100));
  }
  if (p?.phase === 'executing') {
    const total = Math.max(1, selectedCount.value);
    return Math.min(100, Math.round((p.itemsScanned / total) * 100));
  }
  return 0;
});

const isCleaning = computed(() => store.cleaning);
const statusTitle = computed(() =>
  isCleaning.value ? t('deepCleaner.cleaningTitle') : t('deepCleaner.analyzingTitle')
);
const sourceValue = computed(() => {
  const path = store.progress?.currentPath;
  if (path && path.includes('\\')) return path;
  if (store.progress?.message?.startsWith('deepCleaner.')) {
    return t(store.progress.message);
  }
  return path || t('deepCleaner.preparing');
});

const stats = computed(() => {
  return [
    { label: t('deepCleaner.selected'), value: String(selectedCount.value) },
    { label: t('deepCleaner.estimated'), value: formatBytes(selectedBytes.value) },
    { label: t('common.elapsed'), value: t('common.elapsedSeconds', { count: elapsedSec.value }) },
  ];
});
/** Counts up inside the dial while scanning. */
const filesChecked = computed(() => {
  const count = store.progress?.itemsScanned ?? 0;
  return t('deepCleaner.filesChecked', { count: count.toLocaleString() }, count);
});

const selectionOptions = computed(() => [
  { value: 'smart', label: t('deepCleaner.selection.smart') },
  { value: 'all', label: t('deepCleaner.selection.all') },
  { value: 'none', label: t('deepCleaner.selection.none') },
  // Shown (not chosen) once the user ticks items by hand.
  ...(store.selectionMode === 'manual' ? [{ value: 'manual', label: t('deepCleaner.selection.manual') }] : []),
]);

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

// Immediate: after navigating back the page re-mounts with 'system', which may have no findings.
watch(
  () => store.visibleRules,
  (rules) => {
    if (!rules.length) return;
    if (!rules.some((r) => r.group === activeGroup.value)) {
      activeGroup.value = rules[0]?.group ?? 'system';
    }
  },
  { immediate: true }
);

onMounted(() => {
  void store.loadDrives();
});

onUnmounted(() => {
  if (elapsedTimer != null) window.clearInterval(elapsedTimer);
});

function toggleGroupSelectAll() {
  store.setGroupSelected(activeGroup.value, !groupAllSelected.value);
}

function onSelectionMode(mode: string | number) {
  store.applySelectionMode(String(mode) as DeepCleanupSelectionMode);
}

/** Projects and AI models are all "your call", so the tag would sit on every row there. */
function needsReview(rule: DeepCleanupRule): boolean {
  return rule.risk !== 'safe' && rule.group !== 'projects' && rule.group !== 'ai';
}

const activeSelectedBytes = computed(() =>
  activeRules.value.filter((r) => r.selected).reduce((n, r) => n + r.bytes, 0)
);

/** Share of everything found, for the strip under each group name. */
function groupShare(bytes: number): number {
  return foundBytes.value > 0 ? (bytes / foundBytes.value) * 100 : 0;
}

/** Display name of the first running related app (`chrome.exe` → `chrome`). */
function appLabel(rule: DeepCleanupRule): string {
  const image = rule.runningProcesses[0] ?? rule.relatedProcesses[0] ?? '';
  return image.replace(/\.exe$/i, '');
}

function execResult(rule: DeepCleanupRule): DeepCleanupRuleExecResult | undefined {
  return store.resultById[rule.id];
}

function execLabel(item: DeepCleanupRuleExecResult): string {
  const status = t(`deepCleaner.execStatus.${item.status}`);
  if (!item.reason) return status;
  if (item.reason === 'itemsBusy') {
    return `${status}, ${t('deepCleaner.execReason.itemsBusy', { count: item.busyCount })}`;
  }
  if (item.reason === 'itemsFailed') {
    return `${status}, ${t('deepCleaner.execReason.itemsFailed', { count: item.failedCount })}`;
  }
  return `${status}: ${t(execReasonKey(item.reason))}`;
}

/** Item-level rows (projects, AI models, toolchains) get a second line. */
function rowNote(rule: DeepCleanupRule): string {
  if (!rule.displayName && !rule.artifacts?.length && !rule.tags?.length) return reasonHint(rule);
  const tags = (rule.tags ?? []).map((tag) => t(tagLabelKey(rule, tag)));
  return [tags.join(', '), ruleDetail(rule, t), modifiedLabel(rule)].filter(Boolean).join(', ');
}

function modifiedLabel(rule: DeepCleanupRule): string {
  if (!rule.lastModifiedMs) return '';
  const date = new Intl.DateTimeFormat(locale.value, { dateStyle: 'medium' }).format(
    new Date(rule.lastModifiedMs)
  );
  return t('deepCleaner.projects.lastModified', { date });
}

function sizeLabel(rule: DeepCleanupRule): string {
  if (rule.reason === 'measuring') return t('deepCleaner.special.measuring');
  return rule.status === 'unmeasured' ? t('deepCleaner.special.sizeUnknown') : formatBytes(rule.bytes);
}

function reasonHint(rule: DeepCleanupRule): string {
  return rule.reason && rule.reason !== 'discoveryLimited'
    ? t(`deepCleaner.special.reason.${rule.reason}`)
    : '';
}
</script>

<template>
  <PtPageShell :title="t('deepCleaner.title')" content-mode="workspace">
    <template v-if="!isBusy" #actions>
      <PtDeepCleanupDrives
        v-if="store.drives.length > 1"
        :drives="store.drives"
        @toggle="store.setDriveSelected"
      />
    </template>

    <PtOperationWorkspace
      v-if="isBusy"
      :status="statusTitle"
      :title="statusTitle"
      :source-value="sourceValue"
      :progress="progressPct"
      :stats="stats"
      :hint="isCleaning ? t('deepCleaner.cleanHint') : undefined"
      :icon="Layers"
      :in-place="!isCleaning"
      :detail="isCleaning ? undefined : filesChecked"
      :cancel-label="t('common.cancel')"
      @cancel="store.cancel()"
    />

    <div v-if="!isBusy && showResults && foundCount > 0" class="results">
      <PtDeepCleanupResult
        v-if="store.result"
        :result="store.result"
        :rules="store.rules"
        @dismiss="store.dismissResult()"
      />

      <header class="pt-result-head">
        <div>
          <h2>{{ t('deepCleaner.summary', { size: formatBytes(foundBytes) }) }}</h2>
          <p>{{ t('deepCleaner.summaryCount', { count: foundCount }, foundCount) }}</p>
        </div>
        <div class="pt-result-tools">
          <label>
            <span>{{ t('deepCleaner.selectionLabel') }}</span>
            <PtSoftSelect
              :model-value="store.selectionMode"
              :options="selectionOptions"
              :aria-label="t('deepCleaner.selectionLabel')"
              @update:model-value="onSelectionMode"
            />
          </label>
          <button type="button" class="pt-btn" @click="store.scan()">{{ t('deepCleaner.scanAgain') }}</button>
        </div>
      </header>

      <div class="browser">
        <nav class="groups" :aria-label="t('deepCleaner.groupsLabel')">
          <button
            v-for="group in groupNav"
            :key="group.id"
            type="button"
            :aria-current="activeGroup === group.id ? 'true' : undefined"
            @click="activeGroup = group.id"
          >
            <span>{{ group.label }}</span>
            <strong class="pt-figure">{{ formatBytes(group.bytes) }}</strong>
            <span class="pt-cells" aria-hidden="true">
              <span class="fill" data-tone="reclaim" :style="{ '--value': groupShare(group.bytes) }" />
            </span>
            <small>{{ t('deepCleaner.groupSelected', { selected: group.selected, count: group.count }) }}</small>
          </button>
        </nav>

        <section class="detail pt-panel">
          <header>
            <h3>{{ activeGroupMeta?.label }}</h3>
            <span>
              {{ t('deepCleaner.selectedOf', {
                selected: formatBytes(activeSelectedBytes),
                total: formatBytes(activeGroupMeta?.bytes ?? 0),
              }) }}
            </span>
            <button type="button" class="pt-link" @click="toggleGroupSelectAll">
              {{ groupAllSelected ? t('deepCleaner.deselectAll') : t('deepCleaner.selectAll') }}
            </button>
          </header>
          <p v-if="activeGroupLimited" class="pt-notice" data-tone="warning">
            {{ t('deepCleaner.projects.limitedNotice') }}
          </p>

          <ul>
            <li v-for="rule in activeRules" :key="rule.id">
              <label>
                <input
                  type="checkbox"
                  :checked="rule.selected"
                  @change="store.setRuleSelected(rule.id, !rule.selected)"
                />
                <span class="rule-copy">
                  <span class="rule-name">
                    <strong :title="rule.pathHint">{{ ruleTitle(rule, t) }}</strong>
                    <span v-if="needsReview(rule)" class="pt-tag" data-tone="warning" :title="t('deepCleaner.reviewHint')">
                      {{ t('deepCleaner.review') }}
                    </span>
                    <span
                      v-if="rule.active"
                      class="pt-tag"
                      data-tone="warning"
                      :title="t('deepCleaner.projects.activeHint')"
                    >{{ t('deepCleaner.projects.active') }}</span>
                    <span v-if="rule.needsAdmin" class="pt-tag" :title="t('deepCleaner.adminRequiredHint')">
                      {{ t('deepCleaner.status.needsAdmin') }}
                    </span>
                    <span
                      v-if="rule.status === 'requiresClose'"
                      class="pt-tag"
                      data-tone="primary"
                      :title="t('deepCleaner.status.closeAppHint', { app: appLabel(rule) })"
                    >{{ t('deepCleaner.status.closeApp', { app: appLabel(rule) }) }}</span>
                  </span>
                  <small v-if="execResult(rule)" class="outcome" :data-status="execResult(rule)?.status">
                    {{ execLabel(execResult(rule)!) }}
                  </small>
                  <small v-else-if="rowNote(rule)">{{ rowNote(rule) }}</small>
                </span>
                <strong class="size" :title="rule.limited ? t('deepCleaner.status.limitedHint') : reasonHint(rule) || undefined">
                  {{ rule.limited ? t('deepCleaner.status.atLeast', { size: sizeLabel(rule) }) : sizeLabel(rule) }}
                </strong>
              </label>
            </li>
          </ul>
        </section>
      </div>

      <footer class="pt-action-bar">
        <span class="picked">
          {{ selectedBytes ? t('deepCleaner.footerSelected', { size: formatBytes(selectedBytes) }) : '' }}
        </span>
        <button
          type="button"
          class="pt-btn pt-btn-primary"
          :disabled="selectedCount === 0"
          @click="confirmOpen = true"
        >
          {{ t('deepCleaner.cleanCount', { count: selectedCount }, selectedCount) }}
        </button>
      </footer>
    </div>

    <div v-else-if="!isBusy && showResults" class="results">
      <!-- Everything was cleaned: the result still says how much that freed. -->
      <PtDeepCleanupResult
        v-if="store.result"
        :result="store.result"
        :rules="store.rules"
        @dismiss="store.dismissResult()"
      />
      <PtEmptyState class="empty" :title="t('deepCleaner.emptyClean')" :description="t('deepCleaner.emptyCleanBody')">
        <button type="button" class="pt-btn again" @click="store.scan()">{{ t('deepCleaner.scanAgain') }}</button>
      </PtEmptyState>
    </div>

    <!-- Stays while the scan runs, so the dial turns into progress without anything moving. -->
    <div v-else-if="!isCleaning" class="covers" :data-busy="isBusy || undefined">
      <section v-if="!isBusy" class="pt-stage">
        <PtDialButton
          class="scan"
          :segments="coveredSegments"
          :highlight="pointed"
          :title="t('deepCleaner.scan')"
          :detail="t('deepCleaner.areaCount', { count: COVERED_GROUPS.length })"
          @click="store.scan()"
        />
        <p>{{ t('deepCleaner.intro') }}</p>
      </section>
      <header class="pt-section-head">
        <h2 class="pt-section-title">{{ t('deepCleaner.coversTitle') }}</h2>
      </header>
      <dl class="pt-panel pt-choices" @mouseleave="pointed = null">
        <div v-for="(group, i) in COVERED_GROUPS" :key="group" class="pt-choice" @mouseenter="pointed = i">
          <dt>{{ t(`deepCleaner.groups.${group}`) }}</dt>
          <dd>{{ t(`deepCleaner.covers.${group}`) }}</dd>
        </div>
      </dl>
    </div>

    <PtDeepCleanupConfirm
      v-model:open="confirmOpen"
      :rules="store.selectedRules"
      :selected-bytes="selectedBytes"
      @confirm="store.execute()"
    />
  </PtPageShell>
</template>

<style scoped>
.results {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 16px;
  padding-bottom: 20px;
}
.browser {
  display: grid;
  min-height: 0;
  flex: 1;
  grid-template-columns: 236px minmax(0, 1fr);
  gap: 20px;
}
.groups {
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: auto;
}
.groups button {
  display: grid;
  flex: none;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: baseline;
  gap: 6px 10px;
  padding: 9px 12px 11px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: inherit;
  font-size: var(--text-body);
  text-align: left;
  cursor: pointer;
}
.groups button:hover {
  background: var(--muted);
}
.groups button[aria-current='true'] {
  background: color-mix(in oklab, var(--primary) 11%, transparent);
}
.groups button[aria-current='true'] > span:first-child {
  font-weight: 600;
}
.groups strong {
  font-size: var(--text-section);
}
.groups small {
  grid-column: 1 / -1;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.groups .pt-cells {
  --cell: 5px;
  height: 6px;
  grid-column: 1 / -1;
}
.detail {
  display: flex;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
}
.detail header {
  display: flex;
  min-height: 50px;
  flex: none;
  align-items: center;
  gap: 12px;
  padding: 0 18px;
  border-bottom: 1px solid var(--border);
}
.detail h3 {
  margin: 0;
  font-size: var(--text-section);
}
.detail header span {
  flex: 1;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
}
.detail .pt-notice {
  flex: none;
  border-radius: 0;
}
.detail ul {
  min-height: 0;
  flex: 1;
  margin: 0;
  padding: 4px 0;
  overflow: auto;
  list-style: none;
}
.detail label {
  display: flex;
  min-height: 48px;
  align-items: center;
  gap: 12px;
  padding: 5px 18px;
  cursor: pointer;
}
.detail label:hover {
  background: var(--surface-soft);
}
.rule-copy {
  min-width: 0;
  flex: 1;
}
.rule-name {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 8px;
}
.rule-name strong {
  font-size: var(--text-body);
  font-weight: 600;
}
.rule-copy small {
  display: block;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  line-height: 1.45;
}
.rule-copy .outcome {
  color: var(--reclaim-ink);
}
.rule-copy .outcome[data-status='completed'] {
  color: var(--success);
}
.rule-copy .outcome[data-status='failed'] {
  color: var(--destructive-ink);
}
.size {
  flex: none;
  font-size: var(--text-body);
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.again {
  margin-top: 14px;
}
.picked {
  flex: 1;
  color: var(--muted-foreground);
  text-align: right;
  font-variant-numeric: tabular-nums;
}
.empty {
  flex: 1;
}
.covers {
  min-height: 0;
  overflow: auto;
  padding-bottom: 28px;
}
/* As tall as the working view, plus the gap below it, so the list stays where it is
   when the scan starts. */
.covers .pt-stage {
  min-height: 372px;
}
.covers .pt-stage p {
  margin-top: 14px;
}
.covers dl {
  margin: 0;
}
.covers dl > div {
  flex-direction: column;
  gap: 2px;
  padding: 10px;
}
.covers[data-busy] :is(dl, header) {
  opacity: 0.6;
}
.covers dt {
  font-weight: 600;
  line-height: 20px;
}
.covers dd {
  margin: 0;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  line-height: 19px;
  text-wrap: pretty;
}
@media (max-width: 860px) {
  .browser {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
  }
  .groups {
    flex-direction: row;
  }
  .groups button {
    min-width: 170px;
  }
}
</style>
