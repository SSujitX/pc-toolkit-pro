<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import type { CareCategoryId, CareFixResult, CareItem } from '@/lib/models/care';
import { formatBytes } from '@/lib/utils/format';
import { useCareStore } from '@/stores/care-store';
import PtCareRing from './pt-care-ring.vue';
import { categoryName, formatElapsed, itemTitle, reasonText, type RingTone } from './care-ui';

const { t, te } = useI18n();
const store = useCareStore();
const report = computed(() => store.fixReport);

const headline = computed(() => {
  const r = report.value;
  if (!r) return '';
  if (r.stopped) return t('care.engine.summary.stoppedTitle', { count: r.fixed }, r.fixed);
  return r.freedBytes > 0
    ? t('care.engine.summary.titleFreed', { count: r.fixed, size: formatBytes(r.freedBytes) }, r.fixed)
    : t('care.engine.summary.title', { count: r.fixed }, r.fixed);
});

/** Counts that need a look; zeros are left out. */
const leftovers = computed(() => {
  const r = report.value;
  if (!r) return '';
  return (['partial', 'failed', 'skipped'] as const)
    .filter((key) => r[key] > 0)
    .map((key) => t(`care.engine.summary.${key}Count`, { count: r[key] }, r[key]))
    .join(', ');
});

/** One segment per category that was fixed: blue when everything worked, amber when not. */
const segments = computed<RingTone[]>(() => {
  const worst = new Map<CareCategoryId, RingTone>();
  for (const result of report.value?.results ?? []) {
    const tone: RingTone = result.status === 'fixed' ? 'done' : 'found';
    if (tone === 'found' || !worst.has(result.category)) worst.set(result.category, tone);
  }
  return worst.size ? [...worst.values()] : ['skipped'];
});

/** Items that did not get fully fixed, grouped by category in display order. */
const problems = computed(() => {
  const r = report.value;
  if (!r) return [] as { category: CareCategoryId; rows: { result: CareFixResult; title: string }[] }[];
  const items = new Map<string, CareItem>();
  for (const scan of store.scans) for (const item of scan.items) items.set(`${item.category}:${item.id}`, item);
  const groups = new Map<CareCategoryId, { result: CareFixResult; title: string }[]>();
  for (const result of r.results) {
    if (result.status === 'fixed') continue;
    const item = items.get(`${result.category}:${result.itemId}`);
    const rows = groups.get(result.category) ?? [];
    rows.push({ result, title: item ? itemTitle(item, t, te) : result.itemId });
    groups.set(result.category, rows);
  }
  return [...groups].map(([category, rows]) => ({ category, rows }));
});
</script>

<template>
  <div v-if="report" class="care-summary">
    <section class="head">
      <PtCareRing :segments="segments" :size="84" :thickness="9" />
      <div>
        <h2>{{ headline }}</h2>
        <p>
          {{ t('care.engine.summary.elapsed', { time: formatElapsed(report.elapsedMs) }) }}
          <template v-if="leftovers"> {{ leftovers }}.</template>
        </p>
        <p v-if="report.undoable > 0">
          <template v-if="!store.undoOutcome">
            {{ t('care.engine.summary.undoHint', { count: report.undoable }, report.undoable) }}
            <button type="button" class="pt-link" @click="store.undoLastFix()">
              {{ t('care.engine.summary.undoNow') }}
            </button>
          </template>
          <template v-else>
            {{ t('care.engine.summary.undoDone', { restored: store.undoOutcome.restored, skipped: store.undoOutcome.skipped }) }}
          </template>
        </p>
      </div>
    </section>

    <div v-if="store.afterActionCountdown !== null" class="pt-notice" data-tone="warning" role="alert">
      <span class="grow">{{
        t(`care.engine.summary.afterAction.${report.afterAction}`, { seconds: store.afterActionCountdown })
      }}</span>
      <button type="button" class="pt-btn pt-btn-small" @click="store.cancelAfterAction()">
        {{ t(`care.engine.summary.cancelAfterAction.${report.afterAction}`) }}
      </button>
    </div>
    <p v-if="report.afterActionError" class="pt-notice" data-tone="danger">
      {{ t('care.engine.summary.afterActionFailed') }}
    </p>

    <div v-if="problems.length" class="problems pt-panel">
      <section v-for="group in problems" :key="group.category" class="pt-divided">
        <h3>{{ categoryName(group.category, t) }}</h3>
        <ul>
          <li v-for="row in group.rows" :key="row.result.itemId">
            <span>{{ row.title }}</span>
            <small :data-status="row.result.status">
              {{ reasonText(row.result.reason, t, te) || t(`care.engine.summary.${row.result.status}`) }}
            </small>
          </li>
        </ul>
      </section>
    </div>

    <footer class="pt-action-bar">
      <button type="button" class="pt-btn" @click="store.showResults()">
        {{ t('care.engine.summary.backToResults') }}
      </button>
      <button type="button" class="pt-btn pt-btn-primary" @click="store.backToHome()">
        {{ t('care.engine.summary.done') }}
      </button>
    </footer>
  </div>
</template>

<style scoped>
.care-summary {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 14px;
  padding-bottom: 14px;
}
.head {
  display: flex;
  flex: none;
  align-items: center;
  gap: 18px;
}
.head h2 {
  margin: 0;
  font-size: 1.5rem;
  line-height: 1.2;
}
.head p {
  margin: 3px 0 0;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.grow {
  flex: 1;
  font-variant-numeric: tabular-nums;
}
.problems {
  min-height: 0;
  overflow: auto;
}
.problems section {
  padding: 10px 14px;
}
.problems h3 {
  margin: 0 0 4px;
  font-size: 0.875rem;
}
.problems ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.problems li {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
  padding: 3px 0;
  font-size: 0.8125rem;
}
.problems span {
  min-width: 0;
  overflow-wrap: anywhere;
}
.problems small {
  flex: none;
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.problems small[data-status='failed'] {
  color: var(--destructive);
}
.pt-action-bar {
  margin-top: auto;
}
</style>
