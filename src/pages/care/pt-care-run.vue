<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { Check } from '@lucide/vue';
import type { CareCategoryProgress } from '@/lib/models/care';
import { useCareStore } from '@/stores/care-store';
import PtDial from '@/components/custom/pt-dial.vue';
import { categoryName, formatElapsed, middleEllipsis, progressTone } from './care-ui';

const emit = defineEmits<{ stop: [] }>();
const { t } = useI18n();
const store = useCareStore();

const fixing = computed(() => store.view === 'fixing');
const rows = computed<CareCategoryProgress[]>(() => store.progress?.categories ?? []);
const percent = computed(() => store.progress?.percent ?? 0);
const focusCategory = computed(() => store.progress?.currentCategory ?? store.runningCategory);

const title = computed(() => {
  const cat = focusCategory.value;
  if (!cat) {
    if (store.progress?.phase === 'complete') return t('care.engine.scanning.finishing');
    return fixing.value ? t('care.engine.scanning.fixingPreparing') : t('care.engine.scanning.preparing');
  }
  const key = fixing.value ? 'care.engine.scanning.fixingTitle' : 'care.engine.scanning.title';
  return t(key, { category: categoryName(cat, t) });
});

/** Shown in the row of the running check, so it needs no line of its own under the dial. */
const currentText = computed(() => middleEllipsis(store.progress?.currentText ?? '', 36));
const skipDisabled = computed(
  () => !store.runningCategory || store.skipRequested.includes(store.runningCategory) || store.stopping
);

const segments = computed(() => rows.value.map(progressTone));

/** Second line of a check: what it covers, what it reads right now, then what came out. */
function rowNote(row: CareCategoryProgress): string {
  const named = row.category === store.progress?.currentCategory;
  if (row.status === 'running' && named && currentText.value) return currentText.value;
  if (row.status !== 'done' || !row.state) return t(`care.categoryNotes.${row.category}`);
  // While fixing, Core counts the items it fixed.
  if (fixing.value && (row.state === 'clean' || row.state === 'attention')) {
    return t('care.engine.summary.title', { count: row.count }, row.count);
  }
  return t(`care.engine.states.${row.state}`, { count: row.count.toLocaleString() });
}
</script>

<template>
  <div class="care-run">
    <section class="pt-stage">
      <PtDial :segments="segments" :percent="percent" :label="title" busy>
        <strong class="pt-dial-value">{{ Math.floor(percent) }}%</strong>
        <span class="pt-dial-label">{{ formatElapsed(store.progress?.elapsedMs ?? 0) }}</span>
      </PtDial>
      <h2>{{ title }}</h2>
      <div class="pt-stage-actions">
        <button type="button" class="pt-btn" :disabled="skipDisabled" @click="store.skip()">
          {{ t('care.engine.scanning.skip') }}
        </button>
        <button type="button" class="pt-btn" :disabled="store.stopping" @click="emit('stop')">
          {{ store.stopping ? t('care.engine.scanning.stopping') : t('care.engine.scanning.stop') }}
        </button>
      </div>
    </section>

    <header class="pt-section-head">
      <h2 class="pt-section-title">{{ t('care.engine.home.categoriesTitle') }}</h2>
    </header>
    <ul class="pt-panel pt-choices">
      <li
        v-for="row in rows"
        :key="row.category"
        class="pt-choice"
        :data-status="row.status"
        :data-tone="progressTone(row)"
      >
        <span class="mark" aria-hidden="true">
          <span v-if="row.status === 'running'" class="pt-spinner" />
          <Check v-else-if="progressTone(row) === 'done'" :size="18" :stroke-width="2.4" />
        </span>
        <span>
          <strong>{{ categoryName(row.category, t) }}</strong>
          <small>{{ rowNote(row) }}</small>
        </span>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.care-run {
  min-height: 0;
  overflow: auto;
  margin-inline: -4px;
  padding: 0 4px 28px;
}
/* The dial, the line under it and the list keep their places when the scan starts. */
.pt-stage {
  min-height: 334px;
}
.pt-stage h2 {
  margin-top: 12px;
}
.pt-stage-actions {
  margin-top: 12px;
}
li small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
ul {
  margin: 0;
  list-style: none;
}
li {
  transition: opacity 0.2s ease;
}
li[data-status='queued'] {
  opacity: 0.72;
}
li[data-status='running'] {
  background: var(--surface-soft);
}
/* Takes the place of the checkbox on the page before, in the colour of its dial segment. */
.mark {
  display: grid;
  width: 18px;
  height: 18px;
  flex: none !important;
  place-items: center;
  margin-top: 1px;
  color: var(--primary-ink);
}
.mark:empty::before {
  content: '';
  width: 12px;
  height: 12px;
  border-radius: 3px;
  background: var(--cell-empty);
}
li[data-tone='found'] .mark::before {
  background: var(--reclaim);
}
li[data-tone='failed'] .mark::before {
  background: var(--destructive);
}
li[data-tone='skipped'] .mark::before {
  background: color-mix(in oklab, var(--muted-foreground) 45%, var(--cell-empty));
}
li[data-tone='found'] small {
  color: var(--reclaim-ink);
}
</style>
