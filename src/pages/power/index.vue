<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import type { Component } from 'vue';
import { useI18n } from 'vue-i18n';
import { Bed, Lock, LogOut, Minus, Moon, Plus, Power, RotateCcw } from '@lucide/vue';
import PtDial from '@/components/custom/pt-dial.vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import type { PowerAction } from '@/lib/models/actions';
import { gaugeSegments } from '@/lib/utils/dial';
import { usePowerStore } from '@/stores/power-store';

const { t, locale } = useI18n();
const store = usePowerStore();
const amount = ref(30);
const unit = ref<'minutes' | 'hours'>('minutes');
const confirmOpen = ref(false);
const pendingAction = ref<PowerAction | 'schedule' | null>(null);

const actions: { id: PowerAction; needsConfirm: boolean; icon: Component }[] = [
  { id: 'shutdown', needsConfirm: true, icon: Power },
  { id: 'restart', needsConfirm: true, icon: RotateCcw },
  { id: 'sleep', needsConfirm: false, icon: Moon },
  { id: 'hibernate', needsConfirm: false, icon: Bed },
  { id: 'lock', needsConfirm: false, icon: Lock },
  { id: 'signOut', needsConfirm: true, icon: LogOut },
];

/** Core accepts up to 24 hours, whichever unit is chosen. */
const maxAmount = computed(() => (unit.value === 'hours' ? 24 : 1440));
const delaySeconds = computed(() => {
  const value = Math.min(maxAmount.value, Math.max(1, Math.round(Number(amount.value)) || 1));
  return unit.value === 'hours' ? value * 3600 : value * 60;
});

/** One segment is one minute, or one hour. */
const chosen = computed(() => {
  const whole = unit.value === 'hours' ? 24 : 60;
  return gaugeSegments((Math.min(whole, Number(amount.value) || 0) / whole) * 100, 'on', whole);
});
/** Empties while the time runs out; amber, because the PC is about to go off. */
const remaining = computed(() =>
  gaugeSegments((store.countdownSeconds / Math.max(1, store.scheduledSeconds)) * 100, 'found', 60)
);

/* The clock time the PC goes off is what the user plans around, so it is always shown. */
const nowMs = ref(Date.now());
let clock: number | null = null;
onMounted(() => {
  store.ensureCountdown();
  clock = window.setInterval(() => (nowMs.value = Date.now()), 5000);
});
onUnmounted(() => {
  if (clock != null) window.clearInterval(clock);
});

function clockTime(ms: number): string {
  const time = new Intl.DateTimeFormat(locale.value || undefined, { timeStyle: 'short' }).format(new Date(ms));
  const sameDay = new Date(ms).toDateString() === new Date(nowMs.value).toDateString();
  return sameDay ? time : t('power.tomorrowAt', { time });
}
const plannedTime = computed(() => clockTime(nowMs.value + delaySeconds.value * 1000));
const activeTime = computed(() => (store.deadline ? clockTime(store.deadline) : ''));

const confirmText = computed(() => {
  switch (pendingAction.value) {
    case 'schedule':
      return {
        title: t('power.confirm.scheduleTitle', { time: plannedTime.value }),
        message: t('power.confirm.scheduleBody'),
        action: t('power.schedule'),
      };
    case 'restart':
      return {
        title: t('power.confirm.restartTitle'),
        message: t('power.confirm.forcedBody'),
        action: t('power.actions.restart'),
      };
    case 'signOut':
      return {
        title: t('power.confirm.signOutTitle'),
        message: t('power.confirm.signOutBody'),
        action: t('power.actions.signOut'),
      };
    default:
      return {
        title: t('power.confirm.shutdownTitle'),
        message: t('power.confirm.forcedBody'),
        action: t('power.actions.shutdown'),
      };
  }
});

function clickAction(action: PowerAction, needsConfirm: boolean) {
  if (!needsConfirm) {
    void store.execute(action);
    return;
  }
  pendingAction.value = action;
  confirmOpen.value = true;
}

function clickSchedule() {
  clampAmount();
  pendingAction.value = 'schedule';
  confirmOpen.value = true;
}

function onConfirm() {
  if (pendingAction.value === 'schedule') {
    void store.schedule(delaySeconds.value);
  } else if (pendingAction.value) {
    void store.execute(pendingAction.value);
  }
}

function formatCountdown(total: number) {
  const pad = (n: number) => n.toString().padStart(2, '0');
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

function clampAmount() {
  const value = Math.round(Number(amount.value));
  amount.value = Number.isFinite(value) ? Math.min(maxAmount.value, Math.max(1, value)) : 1;
}

/** Minutes move in fives from one full five to the next, hours one by one. */
function step(direction: 1 | -1) {
  const size = unit.value === 'hours' ? 1 : 5;
  const now = Math.round(Number(amount.value)) || 1;
  amount.value = direction > 0 ? (Math.floor(now / size) + 1) * size : (Math.ceil(now / size) - 1) * size;
  clampAmount();
}

function setUnit(next: 'minutes' | 'hours') {
  unit.value = next;
  clampAmount();
}
</script>

<template>
  <PtPageShell :title="t('power.title')">
    <section class="pt-stage timer" :data-active="store.hasActiveSchedule || undefined">
      <template v-if="store.hasActiveSchedule">
        <PtDial :segments="remaining">
          <strong class="pt-dial-value" role="timer" :aria-label="t('power.activeTitle', { time: activeTime })">
            {{ formatCountdown(store.countdownSeconds) }}
          </strong>
        </PtDial>
        <h2>{{ t('power.activeTitle', { time: activeTime }) }}</h2>
        <div class="pt-stage-actions">
          <button type="button" class="pt-btn pt-btn-danger pt-btn-large" :disabled="store.busy" @click="store.cancelSchedule()">
            {{ t('power.cancelSchedule') }}
          </button>
        </div>
      </template>

      <template v-else>
        <!-- A kitchen timer: click the ring or type the number. -->
        <PtDial :segments="chosen" pickable @pick="amount = $event + 1">
          <div class="set">
            <button type="button" class="step" :aria-label="t('power.less')" :disabled="amount <= 1" @click="step(-1)">
              <Minus :size="18" :stroke-width="2" aria-hidden="true" />
            </button>
            <input
              v-model.number="amount"
              class="amount pt-dial-value"
              type="number"
              min="1"
              :max="maxAmount"
              :aria-label="t('power.delay')"
              @change="clampAmount"
            />
            <button type="button" class="step" :aria-label="t('power.more')" :disabled="amount >= maxAmount" @click="step(1)">
              <Plus :size="18" :stroke-width="2" aria-hidden="true" />
            </button>
          </div>
          <span class="pt-dial-label">{{ t(`power.unitName.${unit}`, Number(amount) || 0) }}</span>
        </PtDial>
        <div class="pt-segment unit" role="group" :aria-label="t('power.unit')">
          <button
            v-for="id in ['minutes', 'hours'] as const"
            :key="id"
            type="button"
            :data-active="unit === id"
            :aria-pressed="unit === id"
            @click="setUnit(id)"
          >
            {{ t(`power.${id}`) }}
          </button>
        </div>
        <h2>{{ t('power.plannedAt', { time: plannedTime }) }}</h2>
        <div class="pt-stage-actions">
          <button type="button" class="pt-btn pt-btn-primary pt-btn-large" :disabled="store.busy" @click="clickSchedule">
            {{ t('power.schedule') }}
          </button>
        </div>
      </template>
    </section>

    <section>
      <header class="pt-section-head">
        <h2 class="pt-section-title">{{ t('power.nowTitle') }}</h2>
      </header>
      <div class="actions pt-panel">
        <button
          v-for="action in actions"
          :key="action.id"
          type="button"
          class="action"
          :disabled="store.busy"
          @click="clickAction(action.id, action.needsConfirm)"
        >
          <component :is="action.icon" :size="24" :stroke-width="1.6" aria-hidden="true" />
          {{ t(`power.actions.${action.id}`) }}
        </button>
      </div>
    </section>

    <PtConfirmDialog
      v-model:open="confirmOpen"
      :title="confirmText.title"
      :message="confirmText.message"
      :confirm-text="confirmText.action"
      destructive
      @confirm="onConfirm"
    />
  </PtPageShell>
</template>

<style scoped>
/* Six keys on one strip, split by hairlines. */
.actions {
  display: grid;
  flex: none;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  overflow: hidden;
}
.action {
  display: flex;
  min-height: 108px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  border: 0;
  border-left: 1px solid var(--border);
  background: transparent;
  color: var(--foreground);
  font: inherit;
  font-size: var(--text-body);
  font-weight: 600;
  cursor: pointer;
}
.action:first-child {
  border-left: 0;
}
.action svg {
  color: var(--muted-foreground);
}
.action:hover:not(:disabled) {
  background: color-mix(in oklab, var(--primary) 9%, transparent);
  color: var(--primary-ink);
}
.action:hover:not(:disabled) svg {
  color: var(--primary-ink);
}
.action:focus-visible {
  outline-offset: -3px;
}
.action:disabled {
  opacity: 0.5;
  cursor: default;
}

.set {
  display: flex;
  align-items: center;
  gap: 2px;
}
.amount {
  width: 88px;
  padding: 0 0 2px;
  border: 0;
  border-bottom: 2px solid transparent;
  outline: none;
  background: transparent;
  color: var(--foreground);
  text-align: center;
  appearance: textfield;
}
.amount:hover {
  border-bottom-color: var(--border);
}
.amount:focus {
  border-bottom-color: var(--primary-ink);
}
.amount::-webkit-inner-spin-button {
  display: none;
}
.step {
  display: grid;
  width: 32px;
  height: 32px;
  place-items: center;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--muted-foreground);
  cursor: pointer;
}
.step:hover:not(:disabled) {
  background: var(--muted);
  color: var(--foreground);
}
.step:disabled {
  opacity: 0.35;
  cursor: default;
}
.unit {
  margin-top: 16px;
}
@media (max-width: 820px) {
  .actions {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .action:nth-child(4) {
    border-left: 0;
  }
  .action:nth-child(n + 4) {
    border-top: 1px solid var(--border);
  }
}
</style>
