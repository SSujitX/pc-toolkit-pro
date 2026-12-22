<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { formatBytes } from '@/lib/utils/format';
import {
  closeAppGroupsForRules,
  ruleDetail,
  ruleTitle,
  type DeepCleanupCloseAppGroup,
  type DeepCleanupRule,
} from '@/lib/models/deep-cleaner';
import { DeepCleanerService } from '@/lib/services/api-services';
import { trapDialogFocus } from '@/lib/services/dialog-focus-service';

const open = defineModel<boolean>('open', { default: false });

const props = defineProps<{
  rules: DeepCleanupRule[];
  selectedBytes: number;
}>();

const emit = defineEmits<{ confirm: []; cancel: [] }>();
const { t } = useI18n();

const phase = ref<'plan' | 'force'>('plan');
const selectedCloseIds = ref<string[]>([]);
const closeGroups = ref<DeepCleanupCloseAppGroup[]>([]);
const remainingGroups = ref<DeepCleanupCloseAppGroup[]>([]);
const probing = ref(false);
const closing = ref(false);
/** Bumped on every open/close so replies from an earlier session are ignored. */
let session = 0;
const panel = ref<HTMLElement | null>(null);
let releaseFocus: (() => void) | null = null;

watch(
  panel,
  (el) => {
    releaseFocus?.();
    releaseFocus = el ? trapDialogFocus(el, onDismiss) : null;
  },
  { flush: 'post' }
);
onBeforeUnmount(() => releaseFocus?.());

/** True when the dialog was closed (or reopened) while an await was pending. */
function stale(token: number): boolean {
  return token !== session || !open.value;
}

const planItems = computed(() =>
  [...props.rules].sort((a, b) => b.bytes - a.bytes).map((rule) => ({
    id: rule.id,
    name: ruleTitle(rule, t),
    detail: ruleDetail(rule, t),
    bytes: rule.bytes,
    unmeasured: rule.status === 'unmeasured',
    note: rule.needsAdmin
      ? t('deepCleaner.confirm.needsAdminNote')
      : rule.limited
        ? t('deepCleaner.confirm.limitedNote')
        : rule.group === 'ai' && rule.displayName
          ? t('deepCleaner.ai.confirmNote')
          : rule.group === 'projects'
            ? t('deepCleaner.projects.confirmNote')
            : '',
    warn: rule.needsAdmin,
  }))
);

const selectedCloseGroups = computed(() => {
  const selected = new Set(selectedCloseIds.value);
  return closeGroups.value.filter((group) => selected.has(group.id));
});

const closeNames = computed(() => [
  ...new Set(selectedCloseGroups.value.flatMap((group) => group.processes)),
]);

const primaryLabel = computed(() => {
  if (closing.value) return t('deepCleaner.confirm.closingApps');
  if (phase.value === 'force') return t('deepCleaner.confirm.forceAndContinue');
  if (selectedCloseIds.value.length) {
    return t('deepCleaner.confirm.closeAndContinue', { count: selectedCloseIds.value.length });
  }
  return t('deepCleaner.confirm.startCleanup');
});

watch(
  () => open.value,
  async (isOpen) => {
    const token = ++session;
    if (!isOpen) return;
    phase.value = 'plan';
    selectedCloseIds.value = [];
    remainingGroups.value = [];
    closeGroups.value = [];
    probing.value = true;
    try {
      const names = [
        ...new Set(props.rules.flatMap((rule) => rule.relatedProcesses ?? [])),
      ];
      const running = names.length
        ? await DeepCleanerService.probeRunningProcesses(names)
        : [];
      if (stale(token)) return;
      closeGroups.value = closeAppGroupsForRules(props.rules, running);
      selectedCloseIds.value = closeGroups.value.map((group) => group.id);
    } catch {
      if (!stale(token)) closeGroups.value = [];
    } finally {
      if (token === session) probing.value = false;
    }
  }
);

function toggleCloseGroup(id: string) {
  if (selectedCloseIds.value.includes(id)) {
    selectedCloseIds.value = selectedCloseIds.value.filter((item) => item !== id);
  } else {
    selectedCloseIds.value = [...selectedCloseIds.value, id];
  }
}

function selectAllCloseGroups() {
  selectedCloseIds.value = closeGroups.value.map((group) => group.id);
}

function onCancel() {
  if (closing.value) return;
  open.value = false;
  emit('cancel');
}

/** Overlay / X / Escape: ignored while apps are being closed so the pending close cannot run cleanup. */
function onDismiss() {
  onCancel();
}

function confirmIfOpen(token: number) {
  if (stale(token)) return;
  open.value = false;
  emit('confirm');
}

async function onPrimary() {
  if (closing.value || probing.value) return;
  const token = session;

  if (phase.value === 'force') {
    closing.value = true;
    try {
      const names = [...new Set(remainingGroups.value.flatMap((g) => g.processes))];
      await DeepCleanerService.closeRunningProcesses(names, true);
    } catch {
      /* continue anyway — cleanup still skip-and-continue */
    } finally {
      closing.value = false;
    }
    confirmIfOpen(token);
    return;
  }

  if (!closeNames.value.length) {
    confirmIfOpen(token);
    return;
  }

  closing.value = true;
  try {
    const result = await DeepCleanerService.closeRunningProcesses(closeNames.value, false);
    if (stale(token)) return;
    const remaining = new Set(
      result.targets
        .filter((target) => target.remainingCount > 0 || target.status !== 'closed')
        .map((target) => target.imageName.toLowerCase())
    );
    if (!remaining.size) {
      confirmIfOpen(token);
      return;
    }
    remainingGroups.value = selectedCloseGroups.value
      .map((group) => ({
        ...group,
        processes: group.processes.filter((name) => remaining.has(name.toLowerCase())),
      }))
      .filter((group) => group.processes.length > 0);
    phase.value = 'force';
  } catch {
    confirmIfOpen(token);
  } finally {
    closing.value = false;
  }
}

function skipForce() {
  if (closing.value) return;
  confirmIfOpen(session);
}
</script>

<template>
  <div
    v-if="open"
    class="pt-modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="pt-deep-cleanup-confirm-title"
    :aria-busy="closing || probing"
  >
    <div class="pt-modal-overlay" @click="onDismiss" />
    <div ref="panel" class="pt-modal-panel">
      <header class="pt-modal-head">
        <h2 id="pt-deep-cleanup-confirm-title">
          {{ t('deepCleaner.confirm.title', { count: rules.length, size: formatBytes(selectedBytes) }, rules.length) }}
        </h2>
        <p>{{ t('deepCleaner.confirm.body') }}</p>
      </header>

      <div class="pt-modal-body">
        <section v-if="phase === 'plan' && closeGroups.length" class="apps">
          <header>
            <h3>{{ t('deepCleaner.confirm.closeAppsTitle') }}</h3>
            <button type="button" class="pt-link" @click="selectAllCloseGroups">
              {{ t('deepCleaner.selectAll') }}
            </button>
          </header>
          <p>{{ t('deepCleaner.confirm.closeAppsHint') }}</p>
          <label v-for="group in closeGroups" :key="group.id" :title="group.processes.join(', ')">
            <input
              type="checkbox"
              :checked="selectedCloseIds.includes(group.id)"
              @change="toggleCloseGroup(group.id)"
            />
            {{ group.label ?? t(group.name) }}
          </label>
        </section>

        <section v-else-if="phase === 'force'" class="apps" role="alert">
          <h3>{{ t('deepCleaner.confirm.forceTitle') }}</h3>
          <p>{{ t('deepCleaner.confirm.forceBody') }}</p>
          <p class="stuck">{{ remainingGroups.map((group) => group.label ?? t(group.name)).join(', ') }}</p>
        </section>

        <ul class="plan">
          <li v-for="item in planItems" :key="item.id">
            <span>
              <strong>{{ item.name }}</strong>
              <small>{{ item.detail }}</small>
              <small v-if="item.note" :class="{ warn: item.warn }">{{ item.note }}</small>
            </span>
            <strong>{{ item.unmeasured ? t('deepCleaner.special.sizeUnknown') : formatBytes(item.bytes) }}</strong>
          </li>
        </ul>
      </div>

      <footer class="pt-modal-foot">
        <button v-if="phase === 'force'" type="button" class="pt-btn" :disabled="closing" @click="skipForce">
          {{ t('deepCleaner.confirm.skipAndContinue') }}
        </button>
        <button v-else type="button" class="pt-btn" :disabled="closing" @click="onCancel">
          {{ t('common.cancel') }}
        </button>
        <button
          type="button"
          class="pt-btn"
          :class="phase === 'force' ? 'pt-btn-danger' : 'pt-btn-primary'"
          :disabled="closing || probing"
          @click="onPrimary"
        >
          {{ primaryLabel }}
        </button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.apps {
  margin-bottom: 12px;
  padding: 10px 14px 12px;
  border: 1px solid color-mix(in oklab, var(--reclaim) 45%, var(--border));
  border-radius: var(--radius-control);
  background: color-mix(in oklab, var(--reclaim) 12%, var(--card));
}
.apps header {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.apps h3 {
  margin: 0;
  font-size: var(--text-section);
}
.apps p {
  margin: 2px 0 8px;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  line-height: 1.5;
}
.apps .stuck {
  margin: 0;
  color: var(--foreground);
  font-weight: 600;
}
.apps label {
  display: flex;
  min-height: 28px;
  align-items: center;
  gap: 10px;
  cursor: pointer;
}
.plan {
  margin: 0;
  padding: 0;
  list-style: none;
}
.plan li {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
  padding: 8px 0;
  border-top: 1px solid color-mix(in oklab, var(--border) 75%, transparent);
}
.plan span {
  min-width: 0;
}
.plan strong {
  font-weight: 600;
}
.plan li > strong {
  flex: none;
  font-variant-numeric: tabular-nums;
}
.plan small {
  display: block;
  color: var(--muted-foreground);
  font-size: var(--text-small);
  line-height: 1.45;
}
.plan small.warn {
  color: var(--reclaim-ink);
}
</style>
