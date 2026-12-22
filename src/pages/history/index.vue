<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import PtEmptyState from '@/components/custom/pt-empty-state.vue';
import type { HistoryRecord } from '@/lib/models/history';
import { formatBytes } from '@/lib/utils/format';
import { trapDialogFocus } from '@/lib/services/dialog-focus-service';
import { useHistoryStore } from '@/stores/history-store';

const { t, locale } = useI18n();
const store = useHistoryStore();
const clearOpen = ref(false);
const selected = ref<HistoryRecord | null>(null);

const hasRecords = computed(() => store.records.length > 0);
const detailPanel = ref<HTMLElement | null>(null);
let releaseFocus: (() => void) | null = null;

watch(
  detailPanel,
  (el) => {
    releaseFocus?.();
    releaseFocus = el ? trapDialogFocus(el, closeDetails) : null;
  },
  { flush: 'post' }
);
onBeforeUnmount(() => releaseFocus?.());

onMounted(() => {
  void store.load();
});

function formatDate(ms: number, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(locale.value || undefined, options).format(new Date(ms));
}
function formatTime(ms: number): string {
  return formatDate(ms, { hour: 'numeric', minute: '2-digit' });
}

function dayLabel(ms: number): string {
  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  if (ms >= midnight.getTime()) return t('history.today');
  // Not "minus 24 hours": that is wrong on the days the clock changes.
  midnight.setDate(midnight.getDate() - 1);
  if (ms >= midnight.getTime()) return t('history.yesterday');
  const thisYear = new Date(ms).getFullYear() === new Date().getFullYear();
  return formatDate(ms, {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    ...(thisYear ? {} : { year: 'numeric' }),
  });
}

/** Records arrive newest first, so one pass over them yields the days in order. */
const days = computed(() => {
  const groups: { label: string; records: HistoryRecord[] }[] = [];
  for (const record of store.records) {
    const label = dayLabel(record.startedAtMs);
    const last = groups[groups.length - 1];
    if (last?.label === label) last.records.push(record);
    else groups.push({ label, records: [record] });
  }
  return groups;
});

/** Only results that need attention are marked; a plain row means it worked. */
function outcomeTone(record: HistoryRecord): 'warning' | 'danger' | undefined {
  if (record.outcome === 'failed') return 'danger';
  if (record.outcome === 'completedWithWarnings') return 'warning';
  return undefined;
}

function durationText(record: HistoryRecord): string {
  const seconds = Math.max(1, Math.round((record.finishedAtMs - record.startedAtMs) / 1000));
  if (seconds < 60) return t('history.seconds', { count: seconds }, seconds);
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return t('history.minutes', { count: minutes }, minutes);
  return t('history.hoursMinutes', { hours: Math.floor(minutes / 60), minutes: minutes % 60 });
}

function countText(count: number): string {
  return count > 0 ? count.toLocaleString(locale.value || undefined) : '';
}

/** A count of zero says nothing about a shutdown or a lock, so only real numbers are listed. */
const facts = computed(() => {
  const record = selected.value;
  if (!record) return [];
  const rows = [
    { label: t('history.duration'), value: durationText(record) },
    { label: t('history.released'), value: record.resultBytes ? formatBytes(record.resultBytes) : '' },
    { label: t('history.planned'), value: record.plannedBytes ? formatBytes(record.plannedBytes) : '' },
    { label: t('history.selectedItems'), value: countText(record.selectedItemCount) },
    { label: t('history.changedItems'), value: countText(record.affectedItemCount) },
    { label: t('history.failedItems'), value: countText(record.failedItemCount) },
  ];
  return rows.filter((row) => row.value !== '');
});

function closeDetails() {
  selected.value = null;
}
</script>

<template>
  <PtPageShell :title="t('history.title')" content-mode="workspace">
    <template #actions>
      <button
        v-if="hasRecords"
        type="button"
        class="pt-btn"
        :disabled="store.loading"
        @click="clearOpen = true"
      >
        {{ t('history.clear') }}
      </button>
    </template>

    <PtEmptyState
      v-if="!hasRecords && !store.loading"
      class="empty"
      :title="t('history.emptyTitle')"
      :description="t('history.emptyBody')"
    />

    <div v-else class="log">
      <section v-for="day in days" :key="day.label">
        <h2>{{ day.label }}</h2>
        <div class="pt-panel">
          <button
            v-for="record in day.records"
            :key="record.id"
            type="button"
            class="entry"
            aria-haspopup="dialog"
            @click="selected = record"
          >
            <time class="pt-figure">{{ formatTime(record.startedAtMs) }}</time>
            <span class="entry-copy">
              <strong>{{ t(record.titleKey) }}</strong>
              <small>{{ record.summary }}</small>
            </span>
            <span
              v-if="record.outcome !== 'completed'"
              class="pt-tag"
              :data-tone="outcomeTone(record)"
            >{{ t(`history.outcomes.${record.outcome}`) }}</span>
            <strong v-if="record.resultBytes" class="freed pt-figure">
              {{ formatBytes(record.resultBytes) }}
            </strong>
          </button>
        </div>
      </section>
    </div>

    <div v-if="selected" class="pt-modal" role="dialog" aria-modal="true" aria-labelledby="pt-history-detail-title">
      <div class="pt-modal-overlay" @click="closeDetails" />
      <div ref="detailPanel" class="pt-modal-panel">
        <header class="pt-modal-head">
          <h2 id="pt-history-detail-title">{{ t(selected.titleKey) }}</h2>
          <p>
            {{ formatDate(selected.startedAtMs, { dateStyle: 'long', timeStyle: 'short' }) }},
            {{ t(`history.outcomes.${selected.outcome}`) }}
          </p>
        </header>
        <div class="pt-modal-body">
          <dl class="facts">
            <div v-for="fact in facts" :key="fact.label">
              <dt>{{ fact.label }}</dt>
              <dd class="pt-figure">{{ fact.value }}</dd>
            </div>
          </dl>
          <ul v-if="selected.detailLines.length" class="lines">
            <li v-for="(line, idx) in selected.detailLines" :key="idx">{{ line }}</li>
          </ul>
          <p v-else class="lines">{{ selected.summary }}</p>
        </div>
        <footer class="pt-modal-foot">
          <button type="button" class="pt-btn" data-autofocus @click="closeDetails">
            {{ t('common.close') }}
          </button>
        </footer>
      </div>
    </div>

    <PtConfirmDialog
      v-model:open="clearOpen"
      :title="t('history.clearTitle')"
      :message="t('history.clearBody')"
      :confirm-text="t('history.clear')"
      destructive
      @confirm="store.clear()"
    />
  </PtPageShell>
</template>

<style scoped>
.empty {
  flex: 1;
}
.log {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding-bottom: 20px;
}
.log section + section {
  margin-top: 28px;
}
.log h2 {
  position: sticky;
  z-index: 1;
  top: 0;
  margin: 0;
  padding: 4px 0 10px;
  background: var(--workspace);
  font-size: var(--text-section);
}
.entry {
  display: grid;
  width: 100%;
  min-height: 58px;
  grid-template-columns: 76px minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 12px;
  padding: 6px 18px;
  border: 0;
  background: transparent;
  color: inherit;
  text-align: left;
  cursor: pointer;
}
.entry + .entry {
  border-top: 1px solid color-mix(in oklab, var(--border) 75%, transparent);
}
.log .pt-panel {
  overflow: hidden;
}
.entry:focus-visible {
  outline-offset: -3px;
}
.entry:hover {
  background: var(--surface-soft);
}
.entry time {
  color: var(--muted-foreground);
  font-size: var(--text-body);
  font-variant-numeric: tabular-nums;
  font-weight: 400;
}
.entry-copy {
  min-width: 0;
}
.entry-copy strong {
  display: block;
  font-size: var(--text-body);
  font-weight: 600;
}
.entry-copy small {
  display: block;
  overflow: hidden;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.freed {
  min-width: 82px;
  grid-column: 4;
  font-size: var(--text-body);
  text-align: right;
}
.facts {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 10px 20px;
  margin: 0;
  padding-bottom: 20px;
  border-bottom: 1px solid var(--border);
}
.facts dt {
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.facts dd {
  margin: 0;
  font-size: var(--text-section);
}
.lines {
  margin: 0;
  padding: 12px 0 0;
  line-height: 1.6;
  list-style: none;
  overflow-wrap: anywhere;
}
</style>
