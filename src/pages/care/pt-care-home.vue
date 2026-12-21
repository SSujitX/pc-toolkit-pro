<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import { CARE_AFTER_ACTIONS, CARE_CATEGORY_IDS, type CareAfterAction } from '@/lib/models/care';
import { formatBytes } from '@/lib/utils/format';
import { useCareStore } from '@/stores/care-store';
import PtCareRing from './pt-care-ring.vue';
import { categoryName, type RingTone } from './care-ui';

const { t, locale } = useI18n();
const store = useCareStore();

const afterOptions = computed<{ value: string; label: string }[]>(() =>
  CARE_AFTER_ACTIONS.map((value) => ({ value, label: t(`care.engine.afterActions.${value}`) }))
);

/** The ring shows what the scan will cover: one segment per check, lit when it is selected. */
const segments = computed<RingTone[]>(() =>
  CARE_CATEGORY_IDS.map((id) => (store.selectedCategories.includes(id) ? 'on' : 'off'))
);

const lastWhen = computed(() => {
  const at = store.lastSummary?.atMs;
  if (!at) return '';
  try {
    return new Intl.DateTimeFormat(locale.value || undefined, {
      month: 'short',
      day: 'numeric',
      hour: 'numeric',
      minute: '2-digit',
    }).format(new Date(at));
  } catch {
    return new Date(at).toLocaleString();
  }
});

function onAfterAction(value: string | number) {
  store.setAfterAction(String(value) as CareAfterAction);
}
</script>

<template>
  <div class="care-home">
    <section class="start">
      <button
        type="button"
        class="scan"
        :disabled="!store.selectedCategories.length"
        @click="store.scan()"
      >
        <PtCareRing :segments="segments" :size="212" :thickness="16">
          <span class="scan-face">
            <strong>{{ t('care.engine.home.scan') }}</strong>
            <small>{{
              t('care.engine.home.checkCount', { count: store.selectedCategories.length }, store.selectedCategories.length)
            }}</small>
          </span>
        </PtCareRing>
      </button>
      <p class="pt-note">{{ t(store.autoFix ? 'care.engine.home.scanHintAutoFix' : 'care.engine.home.scanHint') }}</p>
      <p v-if="store.lastSummary" class="pt-note last">
        {{
          t(
            'care.engine.home.lastScan',
            { when: lastWhen, count: store.lastSummary.issues, size: formatBytes(store.lastSummary.bytes) },
            store.lastSummary.issues
          )
        }}
        <button v-if="store.report" type="button" class="pt-link" @click="store.showResults()">
          {{ t('care.engine.home.viewResults') }}
        </button>
      </p>
    </section>

    <section class="setup">
      <header>
        <h2 class="pt-section-title">{{ t('care.engine.home.categoriesTitle') }}</h2>
        <button type="button" class="pt-link" @click="store.setAllCategories(!store.allCategoriesSelected)">
          {{ store.allCategoriesSelected ? t('care.engine.home.selectNone') : t('care.engine.home.selectAll') }}
        </button>
      </header>
      <div class="pt-panel checks">
        <label v-for="id in CARE_CATEGORY_IDS" :key="id" class="check">
          <input
            type="checkbox"
            :checked="store.selectedCategories.includes(id)"
            @change="store.toggleCategory(id)"
          />
          <span>
            <strong>{{ categoryName(id, t) }}</strong>
            <small>{{ t(`care.categoryNotes.${id}`) }}</small>
          </span>
        </label>
      </div>
      <div class="pt-panel after">
        <label class="check">
          <input type="checkbox" :checked="store.autoFix" @change="store.setAutoFix(!store.autoFix)" />
          <span>
            <strong>{{ t('care.engine.home.autoFix') }}</strong>
            <small>{{ t('care.engine.home.autoFixHint') }}</small>
          </span>
        </label>
        <div v-if="store.autoFix" class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('care.engine.home.afterAction') }}</strong>
          </div>
          <PtSoftSelect
            class="after-select"
            :model-value="store.afterAction"
            :options="afterOptions"
            :aria-label="t('care.engine.home.afterAction')"
            @update:model-value="onAfterAction"
          />
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.care-home {
  display: grid;
  grid-template-columns: 268px minmax(0, 1fr);
  align-items: start;
  gap: 28px;
  min-height: 0;
  overflow: auto;
  padding-bottom: 20px;
}
.start {
  position: sticky;
  top: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding-top: 18px;
  text-align: center;
}
.scan {
  display: block;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  cursor: pointer;
}
.scan:disabled {
  cursor: default;
}
.scan-face {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: var(--primary);
  color: var(--primary-foreground);
  transition: background-color 0.15s ease;
}
.scan:hover:not(:disabled) .scan-face {
  background: color-mix(in oklab, var(--primary) 86%, black);
}
.scan:disabled .scan-face {
  background: var(--muted);
  color: var(--muted-foreground);
}
.scan-face strong {
  font-family: var(--font-display);
  font-size: 1.875rem;
  font-stretch: 87.5%;
  font-weight: 600;
  line-height: 1.1;
}
.scan-face small {
  font-size: 0.8125rem;
  opacity: 0.85;
}
.last {
  max-width: 230px;
}
.setup header {
  display: flex;
  min-height: 26px;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 6px;
}
.checks {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  padding: 6px 0;
}
.check {
  display: flex;
  min-height: 46px;
  align-items: center;
  gap: 12px;
  padding: 5px 14px;
  cursor: pointer;
}
.check:hover {
  background: var(--surface-soft);
}
.check strong {
  display: block;
  font-size: 0.8125rem;
  font-weight: 600;
}
.check small {
  display: block;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  line-height: 1.4;
}
.after {
  margin-top: 12px;
  padding: 4px 0;
}
.after .pt-row {
  padding-left: 41px;
}
.after-select {
  width: 150px;
  flex: none;
}
@media (max-width: 940px) {
  .care-home {
    grid-template-columns: minmax(0, 1fr);
    gap: 16px;
  }
  .start {
    position: static;
    padding-top: 4px;
  }
}
@media (max-width: 620px) {
  .checks {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
