<script setup lang="ts">
import { onBeforeUnmount, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { X } from '@lucide/vue';
import { useAppStore } from '@/stores/app-store';

const AUTO_DISMISS_MS = 6000;

const { t } = useI18n();
const app = useAppStore();
let timer: number | null = null;

function clearTimer() {
  if (timer != null) window.clearTimeout(timer);
  timer = null;
}

// Restart the countdown for every new report (a repeat of the same code gets a new id).
watch(
  () => app.lastError?.id,
  (id) => {
    clearTimer();
    if (id == null) return;
    timer = window.setTimeout(() => app.dismissError(id), AUTO_DISMISS_MS);
  },
  { immediate: true }
);
onBeforeUnmount(clearTimer);

function close() {
  clearTimer();
  app.dismissError(app.lastError?.id);
}
</script>

<template>
  <!-- The live region stays mounted so screen readers announce each new message. -->
  <div class="toast-region" role="alert" aria-live="assertive" aria-atomic="true">
    <Transition name="toast">
      <div v-if="app.lastError" :key="app.lastError.id" class="toast">
        <p>{{ t(`errors.codes.${app.lastError.code}`) }}</p>
        <button type="button" class="toast-close" :aria-label="t('common.close')" @click="close">
          <X :size="14" :stroke-width="2" />
        </button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.toast-region {
  position: fixed;
  right: 16px;
  bottom: 16px;
  z-index: 90;
  pointer-events: none;
}
.toast {
  display: flex;
  width: min(380px, calc(100vw - 32px));
  align-items: flex-start;
  gap: 12px;
  padding: 12px 10px 12px 14px;
  border: 1px solid var(--destructive);
  border-radius: var(--radius-panel);
  background: var(--card);
  color: var(--foreground);
  box-shadow: var(--shadow-float);
  pointer-events: auto;
}
.toast p {
  min-width: 0;
  flex: 1;
  margin: 0;
  padding-top: 2px;
  font-size: var(--text-body);
  line-height: 1.45;
}
.toast-close {
  display: grid;
  width: 24px;
  height: 24px;
  flex: none;
  place-items: center;
  border: 0;
  border-radius: var(--radius-tag);
  background: transparent;
  color: var(--muted-foreground);
  cursor: pointer;
}
.toast-close:hover {
  background: var(--muted);
  color: var(--foreground);
}
.toast-enter-active,
.toast-leave-active {
  transition:
    opacity 180ms ease,
    transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(6px);
}
@media (prefers-reduced-motion: reduce) {
  .toast-enter-active,
  .toast-leave-active {
    transition: opacity 120ms linear;
  }
  .toast-enter-from,
  .toast-leave-to {
    transform: none;
  }
}
</style>
