<script setup lang="ts">
import { computed, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { ChevronDown } from '@lucide/vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import type { CareSelectionMode } from '@/lib/models/care';
import { careBytes, careIssueCount, careItemKey, type CareCategoryScan, type CareItem, isOpenAction } from '@/lib/models/care';
import { formatBytes } from '@/lib/utils/format';
import { useCareStore } from '@/stores/care-store';
import {
  actionLabel,
  categoryName,
  formatElapsed,
  itemDetail,
  itemTitle,
  reasonText,
} from './care-ui';

const emit = defineEmits<{ fix: [] }>();
const { t, te } = useI18n();
const store = useCareStore();

/** Collapsed category ids; categories with issues start expanded. */
const collapsed = ref<Set<string>>(
  new Set(store.scans.filter((c) => c.state !== 'issues' && c.state !== 'attention').map((c) => c.category))
);

const selectedCount = computed(() => store.selectedItems.length);

const selectionOptions = computed(() => [
  { value: 'smart', label: t('care.engine.selection.smart') },
  { value: 'all', label: t('care.engine.selection.all') },
  { value: 'none', label: t('care.engine.selection.none') },
  ...(store.selectionMode === 'manual' ? [{ value: 'manual', label: t('care.engine.selection.manual') }] : []),
]);
function onSelectionMode(value: string | number) {
  store.applySelectionMode(String(value) as CareSelectionMode);
}

function toggle(id: string) {
  const next = new Set(collapsed.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  collapsed.value = next;
}

function fixableOf(scan: CareCategoryScan): CareItem[] {
  return scan.items.filter((i) => i.fixable);
}

function categoryChecked(scan: CareCategoryScan): boolean {
  const items = fixableOf(scan);
  return items.length > 0 && items.every((i) => store.selection[careItemKey(i)]);
}

function categoryPartial(scan: CareCategoryScan): boolean {
  const items = fixableOf(scan);
  const on = items.filter((i) => store.selection[careItemKey(i)]).length;
  return on > 0 && on < items.length;
}

function stateLabel(scan: CareCategoryScan): string {
  if (scan.state === 'issues') return t('care.engine.states.issues', { count: careIssueCount(scan).toLocaleString() });
  const state = t(`care.engine.states.${scan.state}`);
  const reason = reasonText(scan.reason, t, te);
  return reason && reason !== state ? `${state}: ${reason}` : state;
}

/* ---------- Item details (click a row to expand) ---------- */
const expanded = ref<Set<string>>(new Set());
const copiedKey = ref<string | null>(null);

function toggleItem(item: CareItem) {
  const key = careItemKey(item);
  const next = new Set(expanded.value);
  if (next.has(key)) next.delete(key);
  else next.add(key);
  expanded.value = next;
}

/** Params shown as facts, in this order; other params are internal and stay hidden. */
const FACT_KEYS = [
  'currentValue',
  'fixValue',
  'current',
  'available',
  'id',
  'source',
  'publisher',
  'seconds',
  'browser',
  'profile',
  'profileFolder',
  'place',
  'target',
  'drive',
  'days',
] as const;
const VALUE_TOKENS = ['notSet', 'unreadable', 'removePolicy'];
/** Technical values shown in a monospace font; names and versions stay in the body font. */
const MONO_FACTS = new Set(['currentValue', 'fixValue', 'id', 'target', 'profileFolder']);

function itemFacts(item: CareItem): { key: string; label: string; value: string; mono: boolean }[] {
  const params = item.params ?? {};
  const facts: { key: string; label: string; value: string; mono: boolean }[] = [];
  for (const key of FACT_KEYS) {
    const raw = params[key];
    if (raw === undefined || raw === '') continue;
    const tokenKey = `care.engine.details.values.${raw}`;
    const value = VALUE_TOKENS.includes(raw) && te(tokenKey) ? t(tokenKey) : raw;
    facts.push({ key, label: t(`care.engine.details.facts.${key}`), value, mono: MONO_FACTS.has(key) });
  }
  if (params.running === 'true') {
    facts.push({
      key: 'running',
      label: t('care.engine.details.facts.running'),
      value: t('care.engine.details.values.browserOpen', { browser: params.browser ?? '' }),
      mono: false,
    });
  }
  return facts;
}

function fixText(item: CareItem): string {
  if (!item.fixable) return t('care.engine.details.notFixable');
  const key = `care.engine.details.fix.${item.category}`;
  return te(key) ? t(key) : t('care.engine.details.fix.generic');
}

async function copyLocation(item: CareItem) {
  if (!item.location) return;
  try {
    await navigator.clipboard.writeText(item.location);
    copiedKey.value = careItemKey(item);
    window.setTimeout(() => {
      if (copiedKey.value === careItemKey(item)) copiedKey.value = null;
    }, 1500);
  } catch {
    // Clipboard unavailable: the location stays selectable in the panel.
  }
}

function itemDisabled(item: CareItem): boolean {
  return !item.fixable || (item.needsAdmin && !(store.report?.isAdmin ?? false));
}
</script>

<template>
  <div class="care-results">
    <header class="pt-result-head">
      <div>
        <h2>
          {{
            store.totalIssues === 0
              ? t(store.pendingChecks ? 'care.engine.results.nothingYet' : 'care.engine.results.allClean')
              : store.totalBytes > 0
                ? t('care.engine.results.summary', { count: store.totalIssues.toLocaleString(), size: formatBytes(store.totalBytes) }, store.totalIssues)
                : t('care.engine.results.summaryNoSize', { count: store.totalIssues.toLocaleString() }, store.totalIssues)
          }}
        </h2>
        <p>
          {{
            store.pendingChecks
              ? t('care.engine.results.pending', { count: store.pendingChecks }, store.pendingChecks)
              : store.totalIssues > 0 && (store.selectionMode === 'smart' || store.selectionMode === 'none')
              ? t(`care.engine.selection.hint.${store.selectionMode}`)
              : t('care.engine.results.elapsed', { time: formatElapsed(store.report?.elapsedMs ?? 0) })
          }}
        </p>
      </div>
      <div class="pt-result-tools">
        <label v-if="store.totalIssues > 0">
          <span>{{ t('care.engine.selection.label') }}</span>
          <PtSoftSelect
            :model-value="store.selectionMode"
            :options="selectionOptions"
            :aria-label="t('care.engine.selection.label')"
            @update:model-value="onSelectionMode"
          />
        </label>
        <button type="button" class="pt-btn" @click="store.scan()">{{ t('care.engine.results.rescan') }}</button>
      </div>
    </header>

    <p v-if="store.report?.stopped" class="pt-notice" data-tone="warning">
      {{ t('care.engine.results.stopped') }}
    </p>
    <p
      v-if="store.totalIssues > 0 && store.selectionMode === 'all'"
      class="pt-notice"
      data-tone="warning"
    >
      {{ t('care.engine.selection.hint.all') }}
    </p>

    <div class="sections pt-panel">
      <section
        v-for="scan in store.scans"
        :key="scan.category"
        class="pt-divided"
        :data-state="scan.state"
      >
        <header class="section-head">
          <input
            v-if="fixableOf(scan).length"
            type="checkbox"
            :checked="categoryChecked(scan)"
            :indeterminate="categoryPartial(scan)"
            :aria-label="categoryName(scan.category, t)"
            @change="store.setCategorySelected(scan.category, !categoryChecked(scan))"
          />
          <span v-else class="no-check"><span v-if="scan.state === 'checking'" class="pt-spinner" /></span>
          <button
            type="button"
            class="section-toggle"
            :disabled="!scan.items.length"
            :aria-expanded="scan.items.length ? !collapsed.has(scan.category) : undefined"
            @click="toggle(scan.category)"
          >
            <h3>{{ categoryName(scan.category, t) }}</h3>
            <span class="section-state">{{ stateLabel(scan) }}</span>
            <span class="section-size">{{ careBytes(scan.items) > 0 ? formatBytes(careBytes(scan.items)) : '' }}</span>
            <ChevronDown v-if="scan.items.length" class="chev" :size="16" :stroke-width="2" aria-hidden="true" />
            <span v-else class="chev-space" />
          </button>
        </header>

        <ul v-if="scan.items.length && !collapsed.has(scan.category)">
          <li v-for="item in scan.items" :key="careItemKey(item)" :data-disabled="itemDisabled(item)">
            <div class="item">
              <input
                v-if="item.fixable"
                type="checkbox"
                :checked="!!store.selection[careItemKey(item)]"
                :disabled="itemDisabled(item)"
                :aria-label="itemTitle(item, t, te)"
                @change="store.setItemSelected(item, !store.selection[careItemKey(item)])"
              />
              <span v-else class="no-check" />
              <button
                type="button"
                class="item-toggle"
                :aria-expanded="expanded.has(careItemKey(item))"
                @click="toggleItem(item)"
              >
                <span class="item-copy">
                  <strong>{{ itemTitle(item, t, te) }}</strong>
                  <small v-if="itemDetail(item, t, te)">{{ itemDetail(item, t, te) }}</small>
                  <small v-else-if="item.location" class="pt-path">{{ item.location }}</small>
                </span>
                <span v-if="item.needsAdmin && !store.report?.isAdmin" class="pt-tag" :title="t('care.engine.badges.adminHint')">
                  {{ t('care.engine.badges.admin') }}
                </span>
                <span v-if="item.risk === 'review'" class="pt-tag" data-tone="warning">
                  {{ t('care.engine.risk.review') }}
                </span>
                <span class="item-size">{{ item.bytes ? formatBytes(item.bytes) : '' }}</span>
              </button>
              <button
                v-if="isOpenAction(item.action)"
                type="button"
                class="pt-btn pt-btn-small"
                @click="store.openAction(item.action!)"
              >
                {{ actionLabel(item.action!, t, te) }}
              </button>
              <ChevronDown class="chev" :data-open="expanded.has(careItemKey(item))" :size="16" :stroke-width="2" aria-hidden="true" />
            </div>

            <dl v-if="expanded.has(careItemKey(item))">
              <template v-for="fact in itemFacts(item)" :key="fact.key">
                <dt>{{ fact.label }}</dt>
                <dd :class="{ 'pt-path': fact.mono, warn: fact.key === 'running' }">{{ fact.value }}</dd>
              </template>
              <template v-if="item.location">
                <dt>{{ t('care.engine.details.location') }}</dt>
                <dd class="location">
                  <code>{{ item.location }}</code>
                  <button type="button" class="pt-link" @click="copyLocation(item)">
                    {{ copiedKey === careItemKey(item) ? t('care.engine.details.copied') : t('care.engine.details.copy') }}
                  </button>
                </dd>
              </template>
              <template v-if="item.count > 1">
                <dt>{{ t('care.engine.details.count') }}</dt>
                <dd>{{ item.count.toLocaleString() }}</dd>
              </template>
              <dt>{{ t('care.engine.details.whatFixDoes') }}</dt>
              <dd>{{ fixText(item) }}</dd>
              <template v-if="item.risk === 'review'">
                <dt>{{ t('care.engine.risk.review') }}</dt>
                <dd>{{ t('care.engine.details.reviewMeaning') }}</dd>
              </template>
              <template v-if="item.needsAdmin && !store.report?.isAdmin">
                <dt>{{ t('care.engine.badges.admin') }}</dt>
                <dd>{{ t('care.engine.details.adminNeeded') }}</dd>
              </template>
            </dl>
          </li>
        </ul>
      </section>
    </div>

    <footer class="pt-action-bar">
      <button type="button" class="pt-btn" @click="store.backToHome()">
        {{ t('care.engine.results.back') }}
      </button>
      <span class="selected">
        {{ store.selectedBytes > 0 ? t('care.engine.results.selectedSize', { size: formatBytes(store.selectedBytes) }) : '' }}
      </span>
      <button type="button" class="pt-btn pt-btn-primary" :disabled="!selectedCount" @click="emit('fix')">
        {{ selectedCount ? t('care.engine.results.fixCount', { count: selectedCount }, selectedCount) : t('care.engine.results.fix') }}
      </button>
    </footer>
  </div>
</template>

<style scoped>
.care-results {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 14px;
  padding-bottom: 20px;
}
.pt-notice {
  flex: none;
}
.sections {
  min-height: 0;
  flex: 1;
  overflow: auto;
}
.section-head {
  display: flex;
  min-height: 50px;
  align-items: center;
  gap: 12px;
  padding: 0 18px;
}
.no-check {
  display: grid;
  width: 18px;
  flex: none;
  place-items: center;
}
.section-toggle,
.item-toggle {
  display: flex;
  min-width: 0;
  min-height: 50px;
  flex: 1;
  align-items: center;
  gap: 12px;
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.section-toggle:disabled {
  cursor: default;
}
.section-head h3 {
  flex: none;
  margin: 0;
  font-size: var(--text-section);
}
.section-state {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  color: var(--muted-foreground);
  font-size: var(--text-body);
  text-overflow: ellipsis;
  white-space: nowrap;
}
[data-state='issues'] .section-state,
[data-state='attention'] .section-state {
  color: var(--reclaim-ink);
  font-weight: 600;
}
[data-state='failed'] .section-state {
  color: var(--destructive-ink);
}
.section-size,
.item-size {
  flex: none;
  font-size: var(--text-body);
  font-variant-numeric: tabular-nums;
}
.section-size {
  font-weight: 600;
}
.item-size {
  min-width: 64px;
  color: var(--muted-foreground);
  text-align: right;
}
.chev,
.chev-space {
  width: 16px;
  flex: none;
  color: var(--muted-foreground);
}
.section-toggle[aria-expanded='true'] .chev,
.chev[data-open='true'] {
  rotate: 180deg;
}
.sections ul {
  margin: 0;
  padding: 0 0 6px;
  list-style: none;
}
.item {
  display: flex;
  min-height: 52px;
  align-items: center;
  gap: 12px;
  padding: 0 18px 0 48px;
}
.item:hover {
  background: var(--surface-soft);
}
.item-toggle {
  min-height: 52px;
}
.item-copy {
  min-width: 0;
  flex: 1;
}
.item-copy strong {
  display: block;
  font-size: var(--text-body);
  font-weight: 500;
}
.item-copy small {
  display: block;
  overflow: hidden;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  text-overflow: ellipsis;
  white-space: nowrap;
}
li[data-disabled='true'] .item-copy strong {
  color: var(--muted-foreground);
}
.sections dl {
  display: grid;
  grid-template-columns: 150px minmax(0, 1fr);
  gap: 6px 14px;
  margin: 0 18px 12px 78px;
  padding: 10px 14px 12px;
  border-radius: var(--radius-control);
  background: var(--surface-soft);
  font-size: var(--text-small);
  line-height: 1.5;
}
.sections dt {
  color: var(--muted-foreground);
}
.sections dd {
  min-width: 0;
  margin: 0;
  overflow-wrap: anywhere;
}
.sections dd.warn {
  color: var(--reclaim-ink);
}
.location {
  display: flex;
  align-items: baseline;
  gap: 10px;
}
.location code {
  min-width: 0;
  user-select: text;
}
.location .pt-link {
  flex: none;
}
.selected {
  flex: 1;
  color: var(--muted-foreground);
  font-size: var(--text-body);
  font-variant-numeric: tabular-nums;
  text-align: right;
}
@media (max-width: 720px) {
  .sections dl {
    grid-template-columns: minmax(0, 1fr);
    margin-left: 48px;
    gap: 2px;
  }
}
</style>
