<script setup lang="ts">
import { computed, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import PtDialButton from '@/components/custom/pt-dial-button.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import { CARE_AFTER_ACTIONS, CARE_CATEGORY_IDS, type CareAfterAction } from '@/lib/models/care';
import { formatBytes } from '@/lib/utils/format';
import { useCareStore } from '@/stores/care-store';
import type { DialTone } from '@/lib/utils/dial';
import { categoryName } from './care-ui';

const { t, locale } = useI18n();
const store = useCareStore();

const afterOptions = computed<{ value: string; label: string }[]>(() =>
  CARE_AFTER_ACTIONS.map((value) => ({ value, label: t(`care.engine.afterActions.${value}`) }))
);

/** The dial shows what the scan will cover: one segment per check, lit when it is selected.
 *  Pointing at a check lifts its segment. */
const pointed = ref<number | null>(null);
const segments = computed<DialTone[]>(() =>
  CARE_CATEGORY_IDS.map((id) => (store.selectedCategories.includes(id) ? 'ready' : 'off'))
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
    <section class="pt-stage">
      <PtDialButton
        class="scan"
        :segments="segments"
        :highlight="pointed"
        :title="t('care.engine.home.scan')"
        :detail="t('care.engine.home.checkCount', { count: store.selectedCategories.length }, store.selectedCategories.length)"
        :disabled="!store.selectedCategories.length"
        @click="store.scan()"
      />
      <p class="hint">{{ t(store.autoFix ? 'care.engine.home.scanHintAutoFix' : 'care.engine.home.scanHint') }}</p>
      <p v-if="store.lastSummary" class="last">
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

    <section>
      <header class="pt-section-head">
        <h2 class="pt-section-title">{{ t('care.engine.home.categoriesTitle') }}</h2>
        <button type="button" class="pt-link" @click="store.setAllCategories(!store.allCategoriesSelected)">
          {{ store.allCategoriesSelected ? t('care.engine.home.selectNone') : t('care.engine.home.selectAll') }}
        </button>
      </header>
      <div class="pt-panel">
        <div class="pt-choices" @mouseleave="pointed = null">
          <label v-for="(id, i) in CARE_CATEGORY_IDS" :key="id" class="pt-choice" @mouseenter="pointed = i">
            <input
              type="checkbox"
              :checked="store.selectedCategories.includes(id)"
              @change="store.toggleCategory(id)"
              @focus="pointed = i"
              @blur="pointed = null"
            />
            <span>
              <strong>{{ categoryName(id, t) }}</strong>
              <small>{{ t(`care.categoryNotes.${id}`) }}</small>
            </span>
          </label>
        </div>
        <div class="after">
          <label class="pt-choice">
            <input type="checkbox" :checked="store.autoFix" @change="store.setAutoFix(!store.autoFix)" />
            <span>
              <strong>{{ t('care.engine.home.autoFix') }}</strong>
              <small>{{ t('care.engine.home.autoFixHint') }}</small>
            </span>
          </label>
          <div v-if="store.autoFix" class="then">
            <span>{{ t('care.engine.home.afterAction') }}</span>
            <PtSoftSelect
              class="after-select"
              :model-value="store.afterAction"
              :options="afterOptions"
              :aria-label="t('care.engine.home.afterAction')"
              @update:model-value="onAfterAction"
            />
          </div>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.care-home {
  min-height: 0;
  overflow: auto;
  /* Lets hover and focus frames at the edge breathe inside the scroll area. */
  margin-inline: -4px;
  padding: 0 4px 28px;
}
/* The dial, the line under it and the list keep their places when the scan starts. */
.pt-stage {
  min-height: 334px;
}
.hint {
  margin-top: 14px;
}
.last {
  margin-top: 2px;
}
.last .pt-link {
  margin-left: 6px;
  font-size: inherit;
}
/* Not a check but what happens afterwards, so it sits below a line of its own. */
.after {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 20px;
  padding: 8px;
  border-top: 1px solid var(--border);
}
.after .pt-choice {
  flex: 1 1 340px;
}
.then {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 12px;
  color: var(--muted-foreground);
}
.after-select {
  width: 160px;
  flex: none;
}
</style>
