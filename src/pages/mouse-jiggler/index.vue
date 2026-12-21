<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import {
  ArrowDownUp,
  Coffee,
  Gauge,
  Hourglass,
  MousePointer2,
  MoveDiagonal,
  Play,
  Route,
  Square,
  Timer,
  TriangleAlert,
  Undo2,
  UserRoundX,
} from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import PtSwitch from '@/components/custom/pt-switch.vue';
import {
  STOP_AFTER_PRESETS,
  type JiggleSpeed,
  type JiggleStyle,
  type JigglerNumberKey,
  type MouseJigglerSettings,
} from '@/lib/models/mouse-jiggler';
import { useMouseJigglerStore } from '@/stores/mouse-jiggler-store';

const { t } = useI18n();
const store = useMouseJigglerStore();

const settings = computed(() => store.state?.settings ?? null);
const status = computed(() => store.state?.status ?? null);
const limits = computed(() => store.state?.limits ?? null);
const running = computed(() => store.running);
const natural = computed(() => settings.value?.style === 'natural');

/* A local clock drives the countdown and the running time between status events. */
const now = ref(Date.now());
let clock: number | null = null;

function span(totalSeconds: number): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (hours > 0) return t('mouseJiggler.span.hoursMinutes', { hours, minutes });
  if (minutes > 0) return t('mouseJiggler.span.minutesSeconds', { minutes, seconds: seconds % 60 });
  return t('mouseJiggler.span.seconds', { seconds });
}

const statusTitle = computed(() =>
  running.value ? t('mouseJiggler.status.runningTitle') : t('mouseJiggler.status.stoppedTitle')
);

const statusBody = computed(() => {
  const s = status.value;
  if (!s) return '';
  if (s.phase === 'moving') return t('mouseJiggler.status.moving');
  if (s.phase === 'waitingForIdle') {
    return t('mouseJiggler.status.waitingForIdle', { time: span(settings.value?.idleSecs ?? 0) });
  }
  if (s.phase === 'waiting') {
    const left = s.nextMoveAtMs == null ? 0 : Math.ceil((s.nextMoveAtMs - now.value) / 1000);
    return t('mouseJiggler.status.nextMove', { time: span(left) });
  }
  if (s.stopReason === 'timeLimit') return t('mouseJiggler.status.stoppedTimeLimit');
  if (s.stopReason === 'unavailable') return t('mouseJiggler.status.stoppedUnavailable');
  return t('mouseJiggler.status.stoppedBody');
});

const statusMeta = computed(() => {
  const s = status.value;
  if (!s) return '';
  const moves = t('mouseJiggler.status.moves', { count: s.moveCount }, s.moveCount);
  if (!s.running || s.startedAtMs == null) return s.moveCount > 0 ? moves : '';
  const parts = [moves, t('mouseJiggler.status.runningFor', { time: span((now.value - s.startedAtMs) / 1000) })];
  if (s.stopAtMs != null) {
    const time = new Date(s.stopAtMs).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    parts.push(t('mouseJiggler.status.stopsAt', { time }));
  }
  return parts.join(' · ');
});

const styleOptions = computed(() => [
  { value: 'natural', label: t('mouseJiggler.style.natural') },
  { value: 'subtle', label: t('mouseJiggler.style.subtle') },
]);

const speedOptions = computed(() => [
  { value: 'slow', label: t('mouseJiggler.speed.slow') },
  { value: 'normal', label: t('mouseJiggler.speed.normal') },
  { value: 'fast', label: t('mouseJiggler.speed.fast') },
]);

function stopAfterLabel(minutes: number): string {
  if (minutes === 0) return t('mouseJiggler.stopAfter.never');
  if (minutes % 60 === 0) return t('mouseJiggler.stopAfter.hours', { count: minutes / 60 }, minutes / 60);
  return t('mouseJiggler.stopAfter.minutes', { count: minutes }, minutes);
}

const stopAfterOptions = computed(() => {
  const current = settings.value?.stopAfterMinutes ?? 0;
  const values: number[] = [...STOP_AFTER_PRESETS];
  // A value edited in the settings file still shows as its own choice.
  if (!values.includes(current)) values.push(current);
  return values.sort((a, b) => a - b).map((value) => ({ value, label: stopAfterLabel(value) }));
});

function save(patch: Partial<MouseJigglerSettings>) {
  void store.saveSettings(patch);
}

/** Core clamps and orders the numbers; show what it actually stored. */
async function commitNumber(key: JigglerNumberKey, event: Event) {
  const input = event.target as HTMLInputElement;
  const value = Math.round(Number(input.value));
  if (input.value.trim() !== '' && Number.isFinite(value)) {
    await store.saveSettings({ [key]: value });
  }
  const stored = store.state?.settings[key];
  if (stored != null) input.value = String(stored);
}

onMounted(() => {
  void store.startWatch();
  clock = window.setInterval(() => {
    now.value = Date.now();
  }, 500);
});

onBeforeUnmount(() => {
  if (clock != null) window.clearInterval(clock);
  store.stopWatch();
});
</script>

<template>
  <PtPageShell :title="t('mouseJiggler.title')" :subtitle="t('mouseJiggler.subtitle')">
    <div v-if="settings && status && limits" class="jiggler-page">
      <section class="card status-card" :class="{ running }" aria-live="polite">
        <span class="status-icon" aria-hidden="true">
          <MousePointer2 :size="22" :stroke-width="1.9" />
        </span>
        <div class="row-copy">
          <strong>{{ statusTitle }}</strong>
          <p>{{ statusBody }}</p>
          <span v-if="statusMeta" class="row-meta">{{ statusMeta }}</span>
          <span v-if="status.lastIssue === 'blocked'" class="row-meta issue" role="alert">
            <TriangleAlert :size="14" :stroke-width="2" aria-hidden="true" />
            {{ t('mouseJiggler.issue.blocked') }}
          </span>
        </div>
        <button
          v-if="running"
          type="button"
          class="pt-btn"
          :disabled="store.working"
          @click="store.stop()"
        >
          <Square :size="15" :stroke-width="2" aria-hidden="true" />
          {{ t('mouseJiggler.stop') }}
        </button>
        <button
          v-else
          type="button"
          class="pt-btn pt-btn-primary"
          :disabled="store.working"
          @click="store.start()"
        >
          <Play :size="16" :stroke-width="2" aria-hidden="true" />
          {{ t('mouseJiggler.start') }}
        </button>
      </section>

      <section class="group">
        <h2 class="group-label">{{ t('mouseJiggler.groups.movement') }}</h2>
        <div class="card">
          <div class="setting-row">
            <span class="row-icon" aria-hidden="true"><Route :size="18" :stroke-width="1.9" /></span>
            <div class="row-copy">
              <strong>{{ t('mouseJiggler.styleLabel') }}</strong>
              <p>
                {{ natural ? t('mouseJiggler.style.naturalBody') : t('mouseJiggler.style.subtleBody') }}
              </p>
            </div>
            <div class="row-control">
              <PtSoftSelect
                :model-value="settings.style"
                :options="styleOptions"
                :aria-label="t('mouseJiggler.styleLabel')"
                @update:model-value="save({ style: $event as JiggleStyle })"
              />
            </div>
          </div>

          <template v-if="natural">
            <div class="setting-row">
              <span class="row-icon" aria-hidden="true">
                <MoveDiagonal :size="18" :stroke-width="1.9" />
              </span>
              <div class="row-copy">
                <strong>{{ t('mouseJiggler.distance') }}</strong>
                <p>{{ t('mouseJiggler.distanceBody') }}</p>
              </div>
              <div class="range">
                <input
                  type="number"
                  inputmode="numeric"
                  step="1"
                  :min="limits.distancePx[0]"
                  :max="limits.distancePx[1]"
                  :value="settings.distanceMinPx"
                  :aria-label="t('mouseJiggler.distanceMin')"
                  @change="commitNumber('distanceMinPx', $event)"
                />
                <span>{{ t('mouseJiggler.rangeTo') }}</span>
                <input
                  type="number"
                  inputmode="numeric"
                  step="1"
                  :min="limits.distancePx[0]"
                  :max="limits.distancePx[1]"
                  :value="settings.distanceMaxPx"
                  :aria-label="t('mouseJiggler.distanceMax')"
                  @change="commitNumber('distanceMaxPx', $event)"
                />
                <span>{{ t('mouseJiggler.unit.pixels') }}</span>
              </div>
            </div>

            <div class="setting-row">
              <span class="row-icon" aria-hidden="true"><Gauge :size="18" :stroke-width="1.9" /></span>
              <div class="row-copy">
                <strong>{{ t('mouseJiggler.speedLabel') }}</strong>
                <p>{{ t('mouseJiggler.speedBody') }}</p>
              </div>
              <div class="row-control">
                <PtSoftSelect
                  :model-value="settings.speed"
                  :options="speedOptions"
                  :aria-label="t('mouseJiggler.speedLabel')"
                  @update:model-value="save({ speed: $event as JiggleSpeed })"
                />
              </div>
            </div>

            <div class="setting-row">
              <span class="row-icon" aria-hidden="true"><Undo2 :size="18" :stroke-width="1.9" /></span>
              <div class="row-copy">
                <strong>{{ t('mouseJiggler.returnToStart') }}</strong>
                <p>{{ t('mouseJiggler.returnToStartBody') }}</p>
              </div>
              <PtSwitch
                :model-value="settings.returnToStart"
                :aria-label="t('mouseJiggler.returnToStart')"
                @update:model-value="save({ returnToStart: $event })"
              />
            </div>
          </template>
        </div>
      </section>

      <section class="group">
        <h2 class="group-label">{{ t('mouseJiggler.groups.timing') }}</h2>
        <div class="card">
          <div class="setting-row">
            <span class="row-icon" aria-hidden="true"><Timer :size="18" :stroke-width="1.9" /></span>
            <div class="row-copy">
              <strong>{{ t('mouseJiggler.interval') }}</strong>
              <p>{{ t('mouseJiggler.intervalBody') }}</p>
            </div>
            <div class="range">
              <input
                type="number"
                inputmode="numeric"
                step="1"
                :min="limits.intervalSecs[0]"
                :max="limits.intervalSecs[1]"
                :value="settings.intervalMinSecs"
                :aria-label="t('mouseJiggler.intervalMin')"
                @change="commitNumber('intervalMinSecs', $event)"
              />
              <span>{{ t('mouseJiggler.rangeTo') }}</span>
              <input
                type="number"
                inputmode="numeric"
                step="1"
                :min="limits.intervalSecs[0]"
                :max="limits.intervalSecs[1]"
                :value="settings.intervalMaxSecs"
                :aria-label="t('mouseJiggler.intervalMax')"
                @change="commitNumber('intervalMaxSecs', $event)"
              />
              <span>{{ t('mouseJiggler.unit.seconds') }}</span>
            </div>
          </div>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <UserRoundX :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('mouseJiggler.onlyWhenIdle') }}</strong>
              <p>{{ t('mouseJiggler.onlyWhenIdleBody') }}</p>
            </div>
            <div v-if="settings.onlyWhenIdle" class="range">
              <input
                type="number"
                inputmode="numeric"
                step="1"
                :min="limits.idleSecs[0]"
                :max="limits.idleSecs[1]"
                :value="settings.idleSecs"
                :aria-label="t('mouseJiggler.idleSecs')"
                @change="commitNumber('idleSecs', $event)"
              />
              <span>{{ t('mouseJiggler.unit.seconds') }}</span>
            </div>
            <PtSwitch
              :model-value="settings.onlyWhenIdle"
              :aria-label="t('mouseJiggler.onlyWhenIdle')"
              @update:model-value="save({ onlyWhenIdle: $event })"
            />
          </div>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <Hourglass :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('mouseJiggler.stopAfterLabel') }}</strong>
              <p>{{ t('mouseJiggler.stopAfterBody') }}</p>
            </div>
            <div class="row-control">
              <PtSoftSelect
                :model-value="settings.stopAfterMinutes"
                :options="stopAfterOptions"
                :aria-label="t('mouseJiggler.stopAfterLabel')"
                @update:model-value="save({ stopAfterMinutes: Number($event) })"
              />
            </div>
          </div>
        </div>
      </section>

      <section class="group">
        <h2 class="group-label">{{ t('mouseJiggler.groups.extras') }}</h2>
        <div class="card">
          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <ArrowDownUp :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('mouseJiggler.scroll') }}</strong>
              <p>{{ t('mouseJiggler.scrollBody') }}</p>
            </div>
            <div v-if="settings.scroll" class="range">
              <span>{{ t('mouseJiggler.scrollUpTo') }}</span>
              <input
                type="number"
                inputmode="numeric"
                step="1"
                :min="limits.scrollNotches[0]"
                :max="limits.scrollNotches[1]"
                :value="settings.scrollNotches"
                :aria-label="t('mouseJiggler.scrollNotches')"
                @change="commitNumber('scrollNotches', $event)"
              />
              <span>{{ t('mouseJiggler.unit.notches') }}</span>
            </div>
            <PtSwitch
              :model-value="settings.scroll"
              :aria-label="t('mouseJiggler.scroll')"
              @update:model-value="save({ scroll: $event })"
            />
          </div>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true"><Coffee :size="18" :stroke-width="1.9" /></span>
            <div class="row-copy">
              <strong>{{ t('mouseJiggler.keepAwake') }}</strong>
              <p>{{ t('mouseJiggler.keepAwakeBody') }}</p>
            </div>
            <PtSwitch
              :model-value="settings.keepAwake"
              :aria-label="t('mouseJiggler.keepAwake')"
              @update:model-value="save({ keepAwake: $event })"
            />
          </div>
        </div>
      </section>

      <section class="group">
        <h2 class="group-label">{{ t('mouseJiggler.groups.notes') }}</h2>
        <div class="card notes">
          <ul>
            <li>{{ t('mouseJiggler.notes.interrupt') }}</li>
            <li>{{ t('mouseJiggler.notes.inputLock') }}</li>
            <li v-if="!store.state?.elevated">{{ t('mouseJiggler.notes.admin') }}</li>
            <li>{{ t('mouseJiggler.notes.detectable') }}</li>
            <li>{{ t('mouseJiggler.notes.startsStopped') }}</li>
          </ul>
        </div>
      </section>
    </div>
  </PtPageShell>
</template>

<style scoped>
.jiggler-page {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  gap: 18px;
  max-width: 760px;
  overflow: auto;
  padding-bottom: 20px;
}
.group {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.group-label {
  margin: 0;
  padding-inline: 4px;
  color: var(--muted-foreground);
  font-size: 0.6875rem;
  font-weight: 650;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}
.card {
  /* Select menus open over the next card. */
  overflow: visible;
  border: 1px solid color-mix(in oklab, var(--border) 78%, transparent);
  border-radius: 16px;
  background: var(--card);
  box-shadow: var(--shadow-card);
}
.status-card {
  display: flex;
  flex: none;
  align-items: center;
  gap: 14px;
  padding: 16px;
}
.status-card.running {
  border-color: color-mix(in oklab, var(--primary) 45%, var(--border));
  background: color-mix(in oklab, var(--primary) 6%, var(--card));
}
.status-icon {
  display: grid;
  width: 44px;
  height: 44px;
  flex: none;
  place-items: center;
  border-radius: 12px;
  background: var(--muted);
  color: var(--muted-foreground);
}
.status-card.running .status-icon {
  background: var(--primary);
  color: var(--primary-foreground);
}
.setting-row {
  display: flex;
  width: 100%;
  min-height: 72px;
  align-items: center;
  gap: 14px;
  border-bottom: 1px solid color-mix(in oklab, var(--border) 70%, transparent);
  padding: 14px 16px;
}
.setting-row:last-child {
  border-bottom: 0;
}
.row-icon {
  display: grid;
  width: 36px;
  height: 36px;
  flex: none;
  place-items: center;
  border-radius: 10px;
  background: color-mix(in oklab, var(--primary) 12%, transparent);
  color: var(--primary);
}
.row-copy {
  min-width: 0;
  flex: 1;
}
.row-copy strong {
  display: block;
  font-size: 0.875rem;
  font-weight: 650;
}
.row-copy p {
  margin: 3px 0 0;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  line-height: 1.4;
}
.row-meta {
  display: block;
  margin-top: 4px;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
  line-height: 1.4;
}
.row-meta.issue {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  color: var(--warning);
}
.row-meta.issue svg {
  flex: none;
  margin-top: 2px;
}
.row-control {
  width: min(180px, 38vw);
  flex: none;
}
.range {
  display: flex;
  flex: none;
  align-items: center;
  gap: 8px;
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.range input {
  width: 68px;
  height: 34px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-soft);
  color: var(--foreground);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
  text-align: center;
  outline: none;
}
.range input:focus {
  border-color: var(--primary);
}
.notes {
  padding: 12px 16px;
}
.notes ul {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding-left: 18px;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
  line-height: 1.45;
}

@media (max-width: 720px) {
  .setting-row,
  .status-card {
    flex-wrap: wrap;
  }
  .row-control {
    width: 100%;
  }
}
</style>
