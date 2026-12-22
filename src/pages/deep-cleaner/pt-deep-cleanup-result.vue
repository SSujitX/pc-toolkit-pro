<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { formatBytes } from '@/lib/utils/format';
import {
  execReasonKey,
  ruleTitle,
  type DeepCleanupRule,
  type DeepCleanupResult,
  type DeepCleanupRuleExecResult,
} from '@/lib/models/deep-cleaner';

const props = defineProps<{
  result: DeepCleanupResult;
  rules: DeepCleanupRule[];
}>();

const emit = defineEmits<{ dismiss: [] }>();
const { t } = useI18n();

/** Only what was not fully removed: the freed total above already covers the rest. */
const problems = computed(() => {
  const byId = new Map(props.rules.map((rule) => [rule.id, rule] as const));
  return props.result.rules
    .filter((item) => item.status !== 'completed')
    .map((item) => {
      const rule = byId.get(item.id);
      return { id: item.id, name: rule ? ruleTitle(rule, t) : item.id, text: problemText(item) };
    });
});

function problemText(item: DeepCleanupRuleExecResult): string {
  const status = t(`deepCleaner.execStatus.${item.status}`);
  const reason = reasonLabel(item);
  return reason ? `${status}, ${reason}` : status;
}

function reasonLabel(item: DeepCleanupRuleExecResult): string {
  if (!item.reason) return '';
  if (item.reason === 'itemsBusy') {
    return t('deepCleaner.execReason.itemsBusy', { count: item.busyCount });
  }
  if (item.reason === 'itemsFailed') {
    return t('deepCleaner.execReason.itemsFailed', { count: item.failedCount });
  }
  return t(execReasonKey(item.reason));
}
</script>

<template>
  <section
    class="pt-notice"
    :data-tone="result.cancelled || problems.length ? 'warning' : 'success'"
    role="status"
  >
    <div>
      <h2>
        {{
          t(
            result.cancelled ? 'deepCleaner.resultPanel.cancelled' : 'deepCleaner.resultPanel.freed',
            { bytes: formatBytes(result.freedBytes), count: result.filesRemoved.toLocaleString() },
            result.filesRemoved
          )
        }}
      </h2>
      <ul v-if="problems.length">
        <li v-for="problem in problems" :key="problem.id">{{ problem.name }}: {{ problem.text }}</li>
      </ul>
      <p v-if="result.busyCount > 0">{{ t('deepCleaner.resultPanel.busyHint') }}</p>
    </div>
    <button type="button" class="pt-link" @click="emit('dismiss')">
      {{ t('deepCleaner.resultPanel.dismiss') }}
    </button>
  </section>
</template>

<style scoped>
.pt-notice {
  max-height: 172px;
  flex: none;
  align-items: flex-start;
  overflow: auto;
}
.pt-notice > div {
  min-width: 0;
  flex: 1;
}
h2 {
  margin: 0;
  font-size: var(--text-section);
  line-height: 1.3;
}
ul {
  margin: 4px 0 0;
  padding: 0;
  list-style: none;
}
ul,
p {
  color: var(--muted-foreground);
}
p {
  margin: 4px 0 0;
}
</style>
