<script setup lang="ts">
/** On/off switch (button with role="switch"). */
defineProps<{
  modelValue: boolean;
  disabled?: boolean;
  ariaLabel?: string;
}>();

const emit = defineEmits<{ 'update:modelValue': [value: boolean] }>();
</script>

<template>
  <button
    type="button"
    role="switch"
    class="pt-switch"
    :class="{ on: modelValue }"
    :aria-checked="modelValue"
    :aria-label="ariaLabel"
    :disabled="disabled"
    @click="emit('update:modelValue', !modelValue)"
  >
    <span class="knob" />
  </button>
</template>

<style scoped>
.pt-switch {
  position: relative;
  width: 38px;
  height: 22px;
  flex: none;
  padding: 0;
  border: 1px solid color-mix(in oklab, var(--foreground) 34%, var(--card));
  border-radius: 999px;
  background: transparent;
  cursor: pointer;
  transition:
    background-color 160ms ease,
    border-color 160ms ease;
}
.knob {
  position: absolute;
  top: 4px;
  left: 4px;
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background: color-mix(in oklab, var(--foreground) 62%, var(--card));
  transition:
    left 160ms ease,
    background-color 160ms ease;
}
.pt-switch.on {
  border-color: var(--primary);
  background: var(--primary);
}
.pt-switch.on .knob {
  left: 20px;
  background: var(--primary-foreground);
}
.pt-switch:disabled {
  cursor: default;
  opacity: 0.45;
}
.pt-switch:focus-visible {
  outline: 2px solid color-mix(in oklab, var(--primary) 70%, transparent);
  outline-offset: 2px;
}
@media (prefers-reduced-motion: reduce) {
  .pt-switch,
  .knob {
    transition: none;
  }
}
</style>
