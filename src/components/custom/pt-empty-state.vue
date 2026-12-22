<script setup lang="ts">
defineProps<{ title: string; description?: string }>();
</script>
<template>
  <div class="pt-empty">
    <h3>{{ title }}</h3>
    <p v-if="description">{{ description }}</p>
    <slot />
  </div>
</template>
<style scoped>
.pt-empty {
  display: grid;
  place-items: center;
  gap: 4px;
  place-content: center;
  min-height: 160px;
  color: var(--muted-foreground);
  text-align: center;
  font-size: var(--text-body);
}
h3 {
  margin: 0;
  color: var(--foreground);
  font-size: var(--text-section);
}
p {
  margin: 0;
}
</style>
