<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { MousePointer2 } from '@lucide/vue';
import PtDial from '@/components/custom/pt-dial.vue';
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
import { gaugeSegments } from '@/lib/utils/dial';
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

/** Seconds until the next move, only while it waits for one. */
const secondsLeft = computed(() => {
  const s = status.value;
  if (s?.phase !== 'waiting' || s.nextMoveAtMs == null) return null;
  return Math.max(0, Math.ceil((s.nextMoveAtMs - now.value) / 1000));
});
/** The dial runs down against the longest pause that can be picked. */
const waitPercent = computed(() => {
  if (secondsLeft.value === null) return running.value ? 100 : 0;
  return (secondsLeft.value / Math.max(1, settings.value?.intervalMaxSecs ?? 1)) * 100;
});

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
  return parts.join(', ');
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
  <PtPageShell :title="t('mouseJiggler.title')">
    <template v-if="settings && status && limits">
      <section class="pt-stage" aria-live="polite">
        <PtDial :segments="gaugeSegments(waitPercent)" :busy="status.phase === 'moving'">
          <template v-if="secondsLeft !== null">
            <strong class="pt-dial-value" :class="secondsLeft < 60 ? 'next' : 'next-long'">{{ span(secondsLeft) }}</strong>
            <span class="pt-dial-label">{{ t('mouseJiggler.status.untilNext') }}</span>
          </template>
          <MousePointer2 v-else class="glyph" :data-on="running || undefined" :size="48" :stroke-width="1.5" aria-hidden="true" />
        </PtDial>
        <h2>{{ statusTitle }}</h2>
        <!-- One line in every phase, so the button below never moves. -->
        <p>{{ secondsLeft !== null ? statusMeta : statusBody }}</p>
        <p v-if="!running && statusMeta">{{ statusMeta }}</p>
        <p v-if="status.lastIssue === 'blocked'" class="issue" role="alert">
          {{ t('mouseJiggler.issue.blocked') }}
        </p>
        <div class="pt-stage-actions">
          <button v-if="running" type="button" class="pt-btn pt-btn-large" :disabled="store.working" @click="store.stop()">
            {{ t('mouseJiggler.stop') }}
          </button>
          <button v-else type="button" class="pt-btn pt-btn-primary pt-btn-large" :disabled="store.working" @click="store.start()">
            {{ t('mouseJiggler.start') }}
          </button>
        </div>
      </section>

      <section class="pt-sheet">
        <h2>{{ t('mouseJiggler.groups.movement') }}</h2>
        <div class="pt-panel">
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.styleLabel') }}</strong>
              <small>
                {{ natural ? t('mouseJiggler.style.naturalBody') : t('mouseJiggler.style.subtleBody') }}
              </small>
            </div>
            <PtSoftSelect
              class="select"
              :model-value="settings.style"
              :options="styleOptions"
              :aria-label="t('mouseJiggler.styleLabel')"
              @update:model-value="save({ style: $event as JiggleStyle })"
            />
          </div>
          <template v-if="natural">
            <div class="pt-row">
              <div class="pt-row-copy">
                <strong>{{ t('mouseJiggler.distance') }}</strong>
              </div>
              <div class="range">
              <input
                type="number"
                class="pt-input num"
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
                class="pt-input num"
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
            <div class="pt-row">
              <div class="pt-row-copy">
                <strong>{{ t('mouseJiggler.speedLabel') }}</strong>
              </div>
              <PtSoftSelect
                class="select"
                :model-value="settings.speed"
                :options="speedOptions"
                :aria-label="t('mouseJiggler.speedLabel')"
                @update:model-value="save({ speed: $event as JiggleSpeed })"
              />
            </div>
            <div class="pt-row">
              <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.returnToStart') }}</strong>
            </div>
              <PtSwitch
              :model-value="settings.returnToStart"
              :aria-label="t('mouseJiggler.returnToStart')"
              @update:model-value="save({ returnToStart: $event })"
            />
            </div>
          </template>
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.scroll') }}</strong>
              <small>{{ t('mouseJiggler.scrollBody') }}</small>
            </div>
            <div v-if="settings.scroll" class="range">
              <span>{{ t('mouseJiggler.scrollUpTo') }}</span>
              <input
                type="number"
                class="pt-input num"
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
        </div>
      </section>

      <section class="pt-sheet">
        <h2>{{ t('mouseJiggler.groups.timing') }}</h2>
        <div class="pt-panel">
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.interval') }}</strong>
              <small>{{ t('mouseJiggler.intervalBody') }}</small>
            </div>
            <div class="range">
              <input
                type="number"
                class="pt-input num"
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
                class="pt-input num"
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
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.onlyWhenIdle') }}</strong>
              <small>{{ t('mouseJiggler.onlyWhenIdleBody') }}</small>
            </div>
            <div v-if="settings.onlyWhenIdle" class="range">
              <input
                type="number"
                class="pt-input num"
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
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.stopAfterLabel') }}</strong>
            </div>
            <PtSoftSelect
              class="select"
              :model-value="settings.stopAfterMinutes"
              :options="stopAfterOptions"
              :aria-label="t('mouseJiggler.stopAfterLabel')"
              @update:model-value="save({ stopAfterMinutes: Number($event) })"
            />
          </div>
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('mouseJiggler.keepAwake') }}</strong>
              <small>{{ t('mouseJiggler.keepAwakeBody') }}</small>
            </div>
            <PtSwitch
              :model-value="settings.keepAwake"
              :aria-label="t('mouseJiggler.keepAwake')"
              @update:model-value="save({ keepAwake: $event })"
            />
          </div>
        </div>
      </section>

      <section class="pt-sheet">
        <h2>{{ t('mouseJiggler.groups.notes') }}</h2>
        <ul class="pt-notes">
          <li>{{ t('mouseJiggler.notes.detectable') }}</li>
          <li v-if="!store.state?.elevated">{{ t('mouseJiggler.notes.admin') }}</li>
          <li>{{ t('mouseJiggler.notes.inputLock') }}</li>
          <li>{{ t('mouseJiggler.notes.startsStopped') }}</li>
        </ul>
      </section>
    </template>
  </PtPageShell>
</template>

<style scoped>
.glyph {
  color: var(--muted-foreground);
}
.glyph[data-on] {
  color: var(--primary-ink);
}
.next {
  font-size: var(--text-dial);
}
.next-long {
  font-size: var(--text-lead);
}
.pt-stage .issue {
  color: var(--warning);
  font-weight: 600;
}
.select {
  width: 150px;
  flex: none;
}
.range {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 8px;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.num {
  width: 68px;
}
@media (max-width: 720px) {
  .pt-row {
    flex-wrap: wrap;
  }
}
</style>
