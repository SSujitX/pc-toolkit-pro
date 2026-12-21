<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue';
import type { Component } from 'vue';
import { useI18n } from 'vue-i18n';
import { Bed, Lock, LogOut, Moon, Power, RotateCcw } from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import type { PowerAction } from '@/lib/models/actions';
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

function setUnit(next: 'minutes' | 'hours') {
  unit.value = next;
  clampAmount();
}
</script>

<template>
  <PtPageShell :title="t('power.title')">
    <div class="actions pt-panel">
      <button
        v-for="action in actions"
        :key="action.id"
        type="button"
        class="action"
        :disabled="store.busy"
        @click="clickAction(action.id, action.needsConfirm)"
      >
        <component :is="action.icon" :size="22" :stroke-width="1.6" aria-hidden="true" />
        {{ t(`power.actions.${action.id}`) }}
      </button>
    </div>

    <section class="timer pt-panel" :data-active="store.hasActiveSchedule">
      <template v-if="store.hasActiveSchedule">
        <div class="countdown" role="timer" :aria-label="t('power.activeTitle', { time: activeTime })">
          <strong class="pt-figure">{{ formatCountdown(store.countdownSeconds) }}</strong>
          <span>{{ t('power.activeTitle', { time: activeTime }) }}</span>
        </div>
        <button type="button" class="pt-btn pt-btn-danger" :disabled="store.busy" @click="store.cancelSchedule()">
          {{ t('power.cancelSchedule') }}
        </button>
      </template>

      <template v-else>
        <div class="timer-form">
          <h2 class="pt-section-title">{{ t('power.scheduleTitle') }}</h2>
          <input
            v-model.number="amount"
            class="amount pt-figure"
            type="number"
            min="1"
            :max="maxAmount"
            :aria-label="t('power.delay')"
            @change="clampAmount"
          />
          <div class="pt-segment" role="group" :aria-label="t('power.unit')">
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
          <span class="planned">{{ t('power.plannedAt', { time: plannedTime }) }}</span>
        </div>
        <button type="button" class="pt-btn pt-btn-primary" :disabled="store.busy" @click="clickSchedule">
          {{ t('power.schedule') }}
        </button>
      </template>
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
  min-height: 104px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  border: 0;
  border-left: 1px solid var(--border);
  background: transparent;
  color: var(--foreground);
  font: inherit;
  font-size: 0.8125rem;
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
  color: var(--primary);
}
.action:hover:not(:disabled) svg {
  color: var(--primary);
}
.action:focus-visible {
  outline-offset: -3px;
}
.action:disabled {
  opacity: 0.5;
  cursor: default;
}

.timer {
  display: flex;
  flex: none;
  flex-wrap: wrap;
  min-height: 72px;
  align-items: center;
  justify-content: space-between;
  gap: 12px 20px;
  padding: 14px;
}
.timer[data-active='true'] {
  border-color: var(--reclaim);
}
.timer-form {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 10px 12px;
}
.timer-form .pt-section-title {
  margin-right: 4px;
}
.amount {
  width: 76px;
  height: 34px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--card);
  color: var(--foreground);
  font-size: 1.0625rem;
  text-align: center;
}
.amount:focus {
  border-color: var(--primary);
  outline: none;
}
.planned {
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.countdown {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 16px;
}
.countdown strong {
  font-size: 2.25rem;
  line-height: 1;
}
.countdown span {
  color: var(--muted-foreground);
  font-size: 0.8125rem;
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
