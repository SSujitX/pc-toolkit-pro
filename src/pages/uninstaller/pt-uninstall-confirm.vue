<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { formatBytes } from '@/lib/utils/format';
import PtProgramIcon from '@/pages/uninstaller/pt-program-icon.vue';
import PtMiddleEllipsis from '@/components/custom/pt-middle-ellipsis.vue';
import { UninstallerService } from '@/lib/services/api-services';
import { trapDialogFocus } from '@/lib/services/dialog-focus-service';
import {
  type InstalledProgram,
  type LeftoverItem,
  type UninstallOptions,
} from '@/lib/models/uninstaller';

const open = defineModel<boolean>('open', { default: false });

const props = defineProps<{
  programs: InstalledProgram[];
  icons: Record<string, string | null>;
  isAdmin: boolean;
}>();

const emit = defineEmits<{
  confirm: [options: UninstallOptions];
  force: [programId: string];
  restartAdmin: [];
}>();

const { t } = useI18n();

const quiet = ref(true);
const scanLeftovers = ref(true);
const createRestorePoint = ref(false);
const panel = ref<HTMLElement | null>(null);
let releaseFocus: (() => void) | null = null;

watch(
  panel,
  (el) => {
    releaseFocus?.();
    releaseFocus = el ? trapDialogFocus(el, onCancel) : null;
  },
  { flush: 'post' }
);
onBeforeUnmount(() => releaseFocus?.());

/** Data folders of the single program being removed (app data and profile dot-folders). */
const related = ref<LeftoverItem[]>([]);
const relatedLoading = ref(false);
let relatedRequest = 0;

async function loadRelated(programId: string) {
  const request = ++relatedRequest;
  related.value = [];
  relatedLoading.value = true;
  try {
    const preview = await UninstallerService.previewRelatedData(programId);
    if (request === relatedRequest) related.value = preview.items;
  } catch {
    // Informational only: the leftover scan after the uninstall still finds these folders.
    if (request === relatedRequest) related.value = [];
  } finally {
    if (request === relatedRequest) relatedLoading.value = false;
  }
}

watch(open, (isOpen) => {
  if (!isOpen) {
    relatedRequest++;
    return;
  }
  // Only pre-tick quick mode when at least one selected installer supports it.
  quiet.value = props.programs.some((p) => p.quietSupported);
  scanLeftovers.value = true;
  createRestorePoint.value = false;
  const only = props.programs.length === 1 ? props.programs[0] : null;
  if (only) {
    void loadRelated(only.id);
  } else {
    related.value = [];
    relatedLoading.value = false;
  }
});

const relatedBytes = computed(() => related.value.reduce((n, i) => n + i.bytes, 0));

const title = computed(() =>
  props.programs.length === 1
    ? t('uninstaller.confirm.titleOne', { name: props.programs[0]?.name ?? '' })
    : t('uninstaller.confirm.titleMany', { count: props.programs.length }, props.programs.length)
);

const totalBytes = computed(() => props.programs.reduce((n, p) => n + p.sizeBytes, 0));
const anyQuiet = computed(() => props.programs.some((p) => p.quietSupported));
const single = computed(() => (props.programs.length === 1 ? props.programs[0] : null));
const canForce = computed(() => single.value?.source === 'desktop');
const needsAdminHint = computed(() => !props.isAdmin && props.programs.some((p) => p.machineWide));

function onCancel() {
  open.value = false;
}

function onConfirm() {
  open.value = false;
  emit('confirm', {
    quiet: quiet.value,
    scanLeftovers: scanLeftovers.value,
    createRestorePoint: createRestorePoint.value && props.isAdmin,
  });
}

function onForce() {
  if (!single.value) return;
  open.value = false;
  emit('force', single.value.id);
}
</script>

<template>
  <div v-if="open" class="pt-modal" role="dialog" aria-modal="true" aria-labelledby="pt-uninstall-confirm-title">
    <div class="pt-modal-overlay" @click="onCancel" />
    <div ref="panel" class="pt-modal-panel">
      <header class="pt-modal-head">
        <h2 id="pt-uninstall-confirm-title">{{ title }}</h2>
        <p v-if="single">
          {{ [single.publisher, single.version, single.sizeBytes ? formatBytes(single.sizeBytes) : ''].filter(Boolean).join(', ') }}
        </p>
        <p v-else>{{ t('uninstaller.confirm.bodyMany') }}</p>
      </header>

      <div class="pt-modal-body">
        <ul v-if="!single" class="programs">
          <li v-for="program in programs" :key="program.id">
            <PtProgramIcon
              :name="program.name"
              :src="icons[program.id]"
              :plated="program.source === 'store'"
              :size="24"
            />
            <span>{{ program.name }}</span>
            <strong>{{ program.sizeBytes ? formatBytes(program.sizeBytes) : '' }}</strong>
          </li>
          <li v-if="totalBytes" class="total">
            <span>{{ t('uninstaller.confirm.total') }}</span>
            <strong>{{ formatBytes(totalBytes) }}</strong>
          </li>
        </ul>

        <div class="options">
          <label :class="{ disabled: !anyQuiet }">
            <input v-model="quiet" type="checkbox" :disabled="!anyQuiet" />
            <span>
              <strong>{{ t('uninstaller.confirm.quiet') }}</strong>
              <small>{{ anyQuiet ? t('uninstaller.confirm.quietHint') : t('uninstaller.confirm.quietUnavailable') }}</small>
            </span>
          </label>
          <label>
            <input v-model="scanLeftovers" type="checkbox" />
            <span>
              <strong>{{ t('uninstaller.confirm.scanLeftovers') }}</strong>
              <small>{{ t('uninstaller.confirm.scanLeftoversHint') }}</small>
            </span>
          </label>
          <label :class="{ disabled: !isAdmin }">
            <input v-model="createRestorePoint" type="checkbox" :disabled="!isAdmin" />
            <span>
              <strong>{{ t('uninstaller.confirm.restorePoint') }}</strong>
              <small>{{
                isAdmin
                  ? t('uninstaller.confirm.restorePointHint')
                  : t('uninstaller.confirm.restorePointNeedsAdmin')
              }}</small>
            </span>
          </label>
        </div>

        <section v-if="relatedLoading || related.length" class="related" aria-live="polite">
          <h3>
            {{ t('uninstaller.confirm.relatedTitle') }}
            <span v-if="relatedLoading" class="pt-spinner" aria-hidden="true" />
            <span v-else-if="relatedBytes" class="pt-figure">{{ formatBytes(relatedBytes) }}</span>
          </h3>
          <p v-if="relatedLoading">{{ t('uninstaller.confirm.relatedLoading') }}</p>
          <template v-else>
            <ul>
              <li v-for="item in related" :key="item.id">
                <PtMiddleEllipsis class="pt-path" :text="item.location" />
                <strong>{{ item.bytes ? formatBytes(item.bytes) : '' }}</strong>
              </li>
            </ul>
            <p>{{ t('uninstaller.confirm.relatedHint') }}</p>
          </template>
        </section>

        <p v-if="needsAdminHint" class="pt-notice" data-tone="warning">
          <span>
            {{ t('uninstaller.confirm.adminHint') }}
            <button type="button" class="pt-link" @click="emit('restartAdmin')">
              {{ t('uninstaller.confirm.restartAdmin') }}
            </button>
          </span>
        </p>

        <p v-if="canForce" class="force">
          {{ t('uninstaller.confirm.forceBody') }}
          <button type="button" class="pt-link" @click="onForce">
            {{ t('uninstaller.confirm.force') }}
          </button>
        </p>
      </div>

      <footer class="pt-modal-foot">
        <button type="button" class="pt-btn" data-autofocus @click="onCancel">{{ t('common.cancel') }}</button>
        <button type="button" class="pt-btn pt-btn-danger" @click="onConfirm">
          {{ t('uninstaller.uninstall') }}
        </button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.programs,
.related ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.programs {
  margin-bottom: 12px;
}
.programs li,
.related li {
  display: flex;
  min-height: 34px;
  align-items: center;
  gap: 12px;
}
.programs li > span:not(.icon) {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.programs strong,
.related li strong {
  flex: none;
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.programs .total {
  border-top: 1px solid var(--border);
  color: var(--muted-foreground);
}
.options {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding-bottom: 14px;
}
.options label {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  cursor: pointer;
}
.options input {
  margin-top: 2px;
}
.options .disabled {
  color: var(--muted-foreground);
}
.options strong {
  display: block;
  font-weight: 600;
}
.options small,
.related p,
.force {
  color: var(--muted-foreground);
  font-size: var(--text-small);
  line-height: 1.5;
}
.related {
  padding: 12px 0;
  border-top: 1px solid var(--border);
}
.related h3 {
  display: flex;
  align-items: center;
  gap: 10px;
  margin: 0 0 4px;
  font-size: var(--text-section);
}
.related h3 .pt-figure {
  margin-left: auto;
}
.related li {
  min-height: 26px;
}
.related .pt-path {
  min-width: 0;
  flex: 1;
  font-size: var(--text-small);
}
.related p {
  margin: 4px 0 0;
}
.force {
  margin: 12px 0 0;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}
</style>
