<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { PAGE_IDS } from '@/lib/models/application-shell';
import { useAppStore } from '@/stores/app-store';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import { useCareStore } from '@/stores/care-store';
import PtCareHome from './pt-care-home.vue';
import PtCareRun from './pt-care-run.vue';
import PtCareResults from './pt-care-results.vue';
import PtCareSummary from './pt-care-summary.vue';
import PtStartupManager from './pt-startup-manager.vue';

type CareTab = 'scan' | 'startup';

const { t } = useI18n();
const store = useCareStore();
const tab = ref<CareTab>('scan');
const stopOpen = ref(false);
const fixOpen = ref(false);

const fixCategoryCount = computed(() => new Set(store.selectedItems.map((i) => i.category)).size);

function selectTab(next: CareTab) {
  if (store.busy) return;
  tab.value = next;
}

// The global search can ask for the Startup tab directly.
const app = useAppStore();
function openRequestedSection() {
  if (app.takePageSection(PAGE_IDS.care) === 'startup') selectTab('startup');
}
onMounted(openRequestedSection);
watch(() => app.pageSection, openRequestedSection);

async function confirmFix() {
  await store.fix(false);
}
</script>

<template>
  <PtPageShell :title="t('care.engine.title')" content-mode="workspace">
    <template #actions>
      <div class="pt-segment" role="tablist">
        <button
          v-for="id in ['scan', 'startup'] as const"
          :key="id"
          type="button"
          role="tab"
          :aria-selected="tab === id"
          :data-active="tab === id"
          :disabled="store.busy && tab !== id"
          @click="selectTab(id)"
        >
          {{ t(`care.engine.tabs.${id}`) }}
        </button>
      </div>
    </template>

    <div v-if="tab === 'startup'" class="care-body">
      <PtStartupManager />
    </div>
    <div v-else class="care-body">
      <PtCareHome v-if="store.view === 'home'" />
      <PtCareRun v-else-if="store.view === 'scanning' || store.view === 'fixing'" @stop="stopOpen = true" />
      <PtCareResults v-else-if="store.view === 'results'" @fix="fixOpen = true" />
      <PtCareSummary v-else-if="store.view === 'summary'" />
    </div>

    <PtConfirmDialog
      v-model:open="stopOpen"
      :title="store.view === 'fixing' ? t('care.engine.scanning.stopFixTitle') : t('care.engine.scanning.stopTitle')"
      :message="store.view === 'fixing' ? t('care.engine.scanning.stopFixMessage') : t('care.engine.scanning.stopMessage')"
      :confirm-text="t('care.engine.scanning.stop')"
      :cancel-text="t('common.cancel')"
      destructive
      @confirm="store.stop()"
    />
    <PtConfirmDialog
      v-model:open="fixOpen"
      :title="t('care.engine.confirm.title')"
      :message="t('care.engine.confirm.message', { count: store.selectedItems.length, categories: fixCategoryCount }, store.selectedItems.length)"
      :confirm-text="t('care.engine.confirm.confirm')"
      :cancel-text="t('common.cancel')"
      destructive
      @confirm="confirmFix"
    />
  </PtPageShell>
</template>

<style scoped>
.care-body {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
}
.care-body > * {
  flex: 1;
  min-height: 0;
}
</style>
