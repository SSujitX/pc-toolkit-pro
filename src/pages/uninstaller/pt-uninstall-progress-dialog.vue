<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { Check } from '@lucide/vue';
import PtMiddleEllipsis from '@/components/custom/pt-middle-ellipsis.vue';
import PtProgramIcon from '@/pages/uninstaller/pt-program-icon.vue';
import {
  LEFTOVER_AREAS,
  type InstalledProgram,
  type LeftoverArea,
  type LeftoverItemStatus,
  type UninstallerProgress,
} from '@/lib/models/uninstaller';
import type { CleanLogEntry, UninstallerOperation } from '@/stores/uninstaller-store';

const props = defineProps<{
  operation: UninstallerOperation;
  progress: UninstallerProgress | null;
  program: InstalledProgram | null;
  iconSrc: string | null;
  queueIndex: number;
  queueTotal: number;
  restorePointRequested: boolean;
  forced: boolean;
  areasDone: LeftoverArea[];
  cleanLog: CleanLogEntry[];
  cleanTotal: number;
  /** Items processed across the whole batch (store-held, independent of the log cap). */
  cleanProcessed: number;
  /** Items that ended with an issue across the whole batch. */
  cleanIssues: number;
}>();

const emit = defineEmits<{ cancel: []; focusUninstaller: [] }>();
const { t } = useI18n();

type StepState = 'pending' | 'active' | 'done';
type StepId = 'restorePoint' | 'uninstall' | 'scan' | 'review';

const phase = computed(() => props.progress?.phase ?? (props.operation === 'cleaning' ? 'cleaning' : 'uninstalling'));
const cleaning = computed(() => props.operation === 'cleaning');
const scanning = computed(() => !cleaning.value && (phase.value === 'scanning' || props.operation === 'scanning'));
const waitingForUser = computed(() => phase.value === 'uninstalling' && !!props.progress?.windowVisible);

/* ---------- Smooth elapsed clock (interpolates between backend ticks) ---------- */
const now = ref(Date.now());
const lastEventAt = ref(Date.now());
const lastElapsedMs = ref(0);
let clock: number | null = null;
watch(
  () => props.progress,
  (p) => {
    lastEventAt.value = Date.now();
    lastElapsedMs.value = p?.elapsedMs ?? 0;
  },
  { immediate: true }
);
watch(
  () => props.operation,
  () => {
    lastEventAt.value = Date.now();
    lastElapsedMs.value = 0;
  }
);
onMounted(() => {
  clock = window.setInterval(() => (now.value = Date.now()), 250);
});
onBeforeUnmount(() => {
  if (clock !== null) window.clearInterval(clock);
  if (tweenFrame !== null) cancelAnimationFrame(tweenFrame);
});
const elapsedLabel = computed(() => {
  const s = Math.max(0, Math.floor((lastElapsedMs.value + (now.value - lastEventAt.value)) / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
});

/* ---------- Steps ---------- */
const steps = computed(() => {
  const ids: StepId[] = [];
  if (props.restorePointRequested && !props.forced) ids.push('restorePoint');
  if (!props.forced) ids.push('uninstall');
  ids.push('scan', 'review');
  const activeId: StepId = cleaning.value
    ? 'review'
    : phase.value === 'restorePoint'
      ? 'restorePoint'
      : scanning.value
        ? 'scan'
        : 'uninstall';
  const activeIndex = ids.indexOf(activeId);
  return ids.map((id, index) => ({
    id,
    label: t(`uninstaller.dialog.steps.${id}`),
    state: (index < activeIndex ? 'done' : index === activeIndex ? 'active' : 'pending') as StepState,
  }));
});

/* ---------- Header copy ---------- */
const title = computed(() => {
  const name = props.program?.name ?? '';
  if (cleaning.value) return t('uninstaller.dialog.cleaningTitle');
  if (phase.value === 'restorePoint') return t('uninstaller.dialog.restorePointTitle');
  if (scanning.value) return t('uninstaller.dialog.scanningTitle', { name });
  return t('uninstaller.dialog.uninstallingTitle', { name });
});

/* ---------- Scan progress ---------- */
const areaRows = computed(() =>
  LEFTOVER_AREAS.map((area) => ({
    area,
    label: t(`uninstaller.progress.areas.${area}`),
    state: (props.areasDone.includes(area)
      ? 'done'
      : props.progress?.area === area
        ? 'active'
        : 'pending') as StepState,
  }))
);
const areasCompleted = computed(() => areaRows.value.filter((r) => r.state === 'done').length);
const scanPercent = computed(() => {
  const active = areaRows.value.some((r) => r.state === 'active') ? 0.5 : 0;
  return Math.min(98, Math.round(((areasCompleted.value + active) / LEFTOVER_AREAS.length) * 100));
});

/* ---------- Clean progress ---------- */
const cleanDone = computed(() => props.cleanProcessed);
const cleanPercent = computed(() =>
  props.cleanTotal ? Math.min(100, Math.round((cleanDone.value / props.cleanTotal) * 100)) : 0
);

/* ---------- Animated counters ---------- */
const shownFound = ref(0);
const shownDone = ref(0);
let tweenFrame: number | null = null;
function tweenCounters() {
  const targetFound = props.progress?.itemsFound ?? 0;
  const targetDone = cleanDone.value;
  const step = (from: number, to: number) => {
    if (from === to) return to;
    const next = from + (to - from) * 0.25;
    return Math.abs(to - next) < 0.5 ? to : next;
  };
  shownFound.value = step(shownFound.value, scanning.value ? targetFound : shownFound.value);
  shownDone.value = step(shownDone.value, cleaning.value ? targetDone : 0);
  const settled =
    (!scanning.value || shownFound.value === targetFound) && (!cleaning.value || shownDone.value === targetDone);
  tweenFrame = settled ? null : requestAnimationFrame(tweenCounters);
}
watch([() => props.progress?.itemsFound, cleanDone, () => props.operation], () => {
  if (tweenFrame === null) tweenFrame = requestAnimationFrame(tweenCounters);
});

/* ---------- Bar, current item, numbers ---------- */
const indeterminate = computed(() => !scanning.value && !cleaning.value);
const barPercent = computed(() => (cleaning.value ? cleanPercent.value : scanning.value ? scanPercent.value : 0));

/** One line under the title: what is being worked on, as a path when there is one. */
const source = computed<{ label: string; path: string | null }>(() => {
  const path = props.progress?.currentPath ?? null;
  if (cleaning.value) return { label: path ? '' : t('uninstaller.dialog.starting'), path };
  if (scanning.value) {
    const area = props.progress?.area;
    return { label: area ? t(`uninstaller.progress.areas.${area}`) : t('uninstaller.dialog.starting'), path };
  }
  if (phase.value === 'restorePoint') return { label: t('uninstaller.dialog.restorePointBody'), path: null };
  return { label: t('uninstaller.dialog.runningBody'), path: null };
});

const stats = computed(() => {
  const elapsed = { label: t('common.elapsed'), value: elapsedLabel.value };
  if (cleaning.value) {
    return [
      {
        label: t('uninstaller.dialog.stats.processed'),
        value: `${Math.round(shownDone.value)} / ${props.cleanTotal}`,
      },
      ...(props.cleanIssues ? [{ label: t('uninstaller.dialog.stats.issues'), value: String(props.cleanIssues) }] : []),
      elapsed,
    ];
  }
  if (scanning.value) {
    return [
      { label: t('uninstaller.dialog.stats.found'), value: String(Math.round(shownFound.value)) },
      elapsed,
    ];
  }
  return [elapsed];
});

/* ---------- Clean log ---------- */
function statusTone(status: LeftoverItemStatus): 'ok' | 'warn' | 'bad' {
  if (status === 'removed' || status === 'notFound') return 'ok';
  if (status === 'pendingReboot' || status === 'skippedNeedAdmin') return 'warn';
  return 'bad';
}

const cancelLabel = computed(() =>
  phase.value === 'uninstalling' ? t('uninstaller.dialog.stopWaiting') : t('common.cancel')
);
const cancellable = computed(() => phase.value === 'uninstalling' || cleaning.value);
const hint = computed(() => {
  if (cleaning.value) return t('uninstaller.dialog.cleanHint');
  if (scanning.value) return t('uninstaller.dialog.scanHint');
  if (phase.value === 'restorePoint') return null;
  return t('uninstaller.dialog.autoContinue');
});
</script>

<template>
  <div class="pt-modal" role="dialog" aria-modal="true" :aria-label="title">
    <div class="pt-modal-overlay" />
    <div class="pt-modal-panel">
      <header class="head">
        <!-- Working spinner around the program's own icon; the percentage is on the bar below. -->
        <span class="working">
          <span class="pt-spinner" aria-hidden="true" />
          <PtProgramIcon
            v-if="program && !cleaning"
            :name="program.name"
            :src="iconSrc"
            :plated="program.source === 'store'"
            :size="26"
          />
        </span>
        <div>
          <h2 :title="title">{{ title }}</h2>
          <p>
            <template v-if="queueTotal > 1 && !cleaning">
              {{ t('uninstaller.dialog.queue', { index: queueIndex, total: queueTotal }) }}
            </template>
            <template v-else-if="program && !cleaning">
              {{ [program.publisher, program.version].filter(Boolean).join(', ') }}
            </template>
          </p>
        </div>
      </header>

      <ol class="steps">
        <li v-for="step in steps" :key="step.id" :data-state="step.state" :aria-current="step.state === 'active' ? 'step' : undefined">
          {{ step.label }}
        </li>
      </ol>

      <div class="pt-modal-body">
        <div v-if="waitingForUser" class="pt-notice" data-tone="warning" role="status">
          <span class="grow">{{ t('uninstaller.dialog.waitingBody') }}</span>
          <button type="button" class="pt-btn pt-btn-small" @click="emit('focusUninstaller')">
            {{ t('uninstaller.dialog.showUninstaller') }}
          </button>
        </div>
        <p v-else class="source">
          <span v-if="source.label">{{ source.label }}</span>
          <PtMiddleEllipsis v-if="source.path" class="pt-path" :text="source.path" />
        </p>

        <div class="bar">
          <span
            class="pt-cells"
            data-busy="true"
            role="progressbar"
            :aria-valuenow="indeterminate ? undefined : barPercent"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-label="title"
          >
            <span v-if="indeterminate" class="sweep" />
            <span v-else class="fill" :style="{ '--value': Math.max(barPercent, 2) }" />
          </span>
          <strong v-if="!indeterminate" class="pt-figure">{{ barPercent }}%</strong>
        </div>

        <dl class="stats">
          <div v-for="stat in stats" :key="stat.label">
            <dt>{{ stat.label }}</dt>
            <dd class="pt-figure">{{ stat.value }}</dd>
          </div>
        </dl>

        <ul v-if="scanning" class="areas">
          <li v-for="row in areaRows" :key="row.area" :data-state="row.state">
            <span class="mark" aria-hidden="true">
              <Check v-if="row.state === 'done'" :size="14" :stroke-width="2.6" />
              <span v-else-if="row.state === 'active'" class="pt-spinner" />
              <span v-else class="block" />
            </span>
            {{ row.label }}
          </li>
        </ul>
        <TransitionGroup v-else-if="cleaning" tag="ul" name="log" class="log">
          <li v-for="entry in cleanLog" :key="entry.key" :data-tone="statusTone(entry.status)">
            <PtMiddleEllipsis class="pt-path" :text="entry.location" />
            <span>{{ t(`uninstaller.dialog.itemStatus.${entry.status}`) }}</span>
          </li>
        </TransitionGroup>
      </div>

      <footer class="pt-modal-foot">
        <p v-if="hint" class="pt-note">{{ hint }}</p>
        <button v-if="cancellable" type="button" class="pt-btn" @click="emit('cancel')">
          {{ cancelLabel }}
        </button>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.head {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 20px 20px 14px;
}
.head > div {
  min-width: 0;
}
.head h2 {
  margin: 0;
  overflow: hidden;
  font-size: var(--text-lead);
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.head p {
  margin: 2px 0 0;
  color: var(--muted-foreground);
  font-size: var(--text-body);
}
.working {
  --spinner-size: 46px;
  --spinner-width: 3px;
  display: grid;
  flex: none;
  place-items: center;
}
.working > * {
  grid-area: 1 / 1;
}
/* The steps are a real sequence, so they read left to right with one block per step. */
.steps {
  display: flex;
  gap: 6px;
  margin: 0;
  padding: 0 20px 14px;
  list-style: none;
}
.steps li {
  flex: 1;
  padding-top: 7px;
  border-top: 5px solid var(--cell-empty);
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.steps li[data-state='done'] {
  border-top-color: var(--primary);
}
.steps li[data-state='active'] {
  border-top-color: color-mix(in oklab, var(--primary) 50%, var(--cell-empty));
  color: var(--foreground);
  font-weight: 600;
}
.grow {
  flex: 1;
}
/* Fixed height: paths flash by and must not move the bar. */
.source {
  display: flex;
  height: 20px;
  align-items: center;
  gap: 10px;
  margin: 0;
  overflow: hidden;
  color: var(--muted-foreground);
  white-space: nowrap;
}
.source > span:first-child {
  flex: none;
}
.source .pt-path {
  min-width: 0;
  flex: 0 1 auto;
  font-size: var(--text-small);
}
.bar {
  display: flex;
  height: 28px;
  align-items: center;
  gap: 12px;
}
.bar .pt-cells {
  flex: 1;
}
.bar strong {
  min-width: 40px;
  font-size: var(--text-section);
  text-align: right;
}
.stats {
  display: flex;
  gap: 28px;
  margin: 8px 0 14px;
}
.stats dt {
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.stats dd {
  margin: 0;
  font-size: var(--text-section);
}
.areas {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px 20px;
  margin: 0;
  padding: 12px 0 0;
  border-top: 1px solid var(--border);
  list-style: none;
}
.areas li {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--muted-foreground);
}
.areas li[data-state='active'],
.areas li[data-state='done'] {
  color: var(--foreground);
}
.mark {
  --spinner-size: 14px;
  display: grid;
  width: 16px;
  flex: none;
  place-items: center;
  color: var(--primary-ink);
}
.block {
  width: 8px;
  height: 8px;
  background: var(--cell-empty);
}
.log {
  height: 168px;
  margin: 0;
  padding: 10px 0 0;
  overflow: hidden;
  border-top: 1px solid var(--border);
  list-style: none;
}
.log li {
  display: flex;
  height: 24px;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
}
.log .pt-path {
  min-width: 0;
  font-size: var(--text-small);
}
.log li > span:last-child {
  flex: none;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.log li[data-tone='warn'] > span:last-child {
  color: var(--reclaim-ink);
}
.log li[data-tone='bad'] > span:last-child {
  color: var(--destructive-ink);
}
.log-enter-active,
.log-move {
  transition:
    opacity 200ms ease,
    transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
}
.log-enter-from {
  opacity: 0;
  transform: translateY(-6px);
}
.log-leave-active {
  display: none;
}
.pt-modal-foot {
  justify-content: space-between;
}
.pt-modal-foot .pt-note {
  min-width: 0;
  flex: 1;
}
@media (prefers-reduced-motion: reduce) {
  .log-enter-active,
  .log-move {
    transition: none;
  }
}
</style>
