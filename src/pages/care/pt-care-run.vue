<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { Check } from '@lucide/vue';
import type { CareCategoryProgress } from '@/lib/models/care';
import { useCareStore } from '@/stores/care-store';
import PtCareRing from './pt-care-ring.vue';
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

const currentText = computed(() => middleEllipsis(store.progress?.currentText ?? '', 84));
const skipDisabled = computed(
  () => !store.runningCategory || store.skipRequested.includes(store.runningCategory) || store.stopping
);

const segments = computed(() => rows.value.map(progressTone));

/** Text on the right of a finished check; clean checks get a tick instead. */
function rowNote(row: CareCategoryProgress): string {
  if (row.status === 'queued') return '';
  if (row.count > 0) return row.count.toLocaleString();
  if (row.status === 'running' || row.state === 'clean' || !row.state) return '';
  return t(`care.engine.states.${row.state}`);
}
</script>

<template>
  <div class="care-run">
    <ul class="rail pt-panel" :aria-label="t('care.engine.home.categoriesTitle')">
      <li v-for="row in rows" :key="row.category" :data-status="row.status" :data-tone="progressTone(row)">
        <span class="mark" aria-hidden="true">
          <span v-if="row.status === 'running'" class="pt-spinner" />
          <Check v-else-if="progressTone(row) === 'done'" :size="15" :stroke-width="2.5" />
          <span v-else class="block" />
        </span>
        <span class="name">{{ categoryName(row.category, t) }}</span>
        <span class="note">{{ rowNote(row) }}</span>
      </li>
    </ul>

    <section class="stage">
      <PtCareRing :segments="segments" :percent="percent" :size="212" :thickness="16" busy>
        <div class="ring-copy">
          <strong class="pt-figure">{{ Math.floor(percent) }}%</strong>
          <span>{{ formatElapsed(store.progress?.elapsedMs ?? 0) }}</span>
        </div>
      </PtCareRing>
      <h2>{{ title }}</h2>
      <!-- Paths get the path face; the name of a check or program is ordinary text. -->
      <component
        :is="currentText.includes('\\') ? 'code' : 'span'"
        class="current-text"
        :title="store.progress?.currentText ?? ''"
        >{{ currentText }}</component
      >
      <div class="controls">
        <button type="button" class="pt-btn" :disabled="skipDisabled" @click="store.skip()">
          {{ t('care.engine.scanning.skip') }}
        </button>
        <button type="button" class="pt-btn" :disabled="store.stopping" @click="emit('stop')">
          {{ store.stopping ? t('care.engine.scanning.stopping') : t('care.engine.scanning.stop') }}
        </button>
      </div>
    </section>
  </div>
</template>

<style scoped>
.care-run {
  display: grid;
  height: 100%;
  min-height: 0;
  grid-template-columns: minmax(230px, 290px) minmax(0, 1fr);
  align-items: start;
  gap: 24px;
  overflow: auto;
  padding-bottom: 20px;
}
.rail {
  margin: 0;
  padding: 6px 0;
  list-style: none;
}
.rail li {
  display: flex;
  height: 36px;
  align-items: center;
  gap: 10px;
  padding: 0 14px;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.rail li[data-status='running'] {
  background: color-mix(in oklab, var(--primary) 9%, transparent);
  color: var(--foreground);
  font-weight: 600;
}
.rail li[data-status='done'] {
  color: var(--foreground);
}
.mark {
  display: grid;
  width: 16px;
  flex: none;
  place-items: center;
  color: var(--primary);
}
.block {
  width: 9px;
  height: 9px;
  background: var(--cell-empty);
}
.rail li[data-tone='found'] .block {
  background: var(--reclaim);
}
.rail li[data-tone='failed'] .block {
  background: var(--destructive);
}
.rail li[data-tone='skipped'] .block {
  background: color-mix(in oklab, var(--muted-foreground) 45%, var(--cell-empty));
}
.name {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.note {
  flex: none;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
}
.rail li[data-tone='found'] .note {
  color: var(--reclaim-ink);
  font-weight: 600;
}
.stage {
  display: flex;
  min-width: 0;
  flex-direction: column;
  align-items: center;
  padding-top: 30px;
}
.ring-copy {
  display: flex;
  flex-direction: column;
  align-items: center;
}
.ring-copy strong {
  font-size: 2.875rem;
  line-height: 1;
}
.ring-copy span {
  margin-top: 4px;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
}
.stage h2 {
  margin: 20px 0 0;
  font-size: 1.1875rem;
}
/* Fixed height: paths flash by here and must not move the buttons. */
.current-text {
  display: block;
  width: min(620px, 100%);
  height: 1.5em;
  margin-top: 4px;
  overflow: hidden;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  line-height: 1.5;
  text-align: center;
  white-space: nowrap;
}
.controls {
  display: flex;
  gap: 8px;
  margin-top: 18px;
}
@media (max-width: 860px) {
  .care-run {
    grid-template-columns: minmax(0, 1fr);
  }
  .stage {
    order: -1;
    padding-top: 0;
  }
}
</style>
