<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { formatBytes } from '@/lib/utils/format';
import type { LeftoverCleanResult, UninstallReport, UninstallStatus } from '@/lib/models/uninstaller';

const props = defineProps<{
  reports: UninstallReport[];
  cleanResult: LeftoverCleanResult | null;
  hadLeftovers: boolean;
  /** Programs whose leftovers were scanned without running an uninstaller (force / removed elsewhere). */
  scannedPrograms: Array<{ id: string; name: string }>;
}>();

const emit = defineEmits<{ done: []; openBackups: [] }>();
const { t } = useI18n();

function tone(status: UninstallStatus): 'ok' | 'warn' | 'bad' {
  if (status === 'completed') return 'ok';
  if (status === 'completedRebootRequired' || status === 'cancelled') return 'warn';
  return 'bad';
}

const heading = computed(() => {
  const done = props.reports.filter((r) => tone(r.status) === 'ok' || r.status === 'completedRebootRequired');
  if (props.reports.length === 1 && done.length === 1) {
    return t('uninstaller.summary.titleOne', { name: done[0]?.programName ?? '' });
  }
  if (props.reports.length) {
    return t('uninstaller.summary.titleMany', { count: done.length, total: props.reports.length }, done.length);
  }
  return props.cleanResult ? t('uninstaller.summary.leftoversCleaned') : t('uninstaller.summary.leftoversKept');
});

const leftoverLine = computed(() => {
  if (props.cleanResult) {
    return t(
      'uninstaller.summary.cleanResult',
      {
        removed: props.cleanResult.removedCount,
        bytes: formatBytes(props.cleanResult.freedBytes),
      },
      props.cleanResult.removedCount
    );
  }
  return props.hadLeftovers ? t('uninstaller.summary.leftoversKept') : t('uninstaller.summary.noLeftovers');
});
</script>

<template>
  <div class="summary">
    <h2>{{ heading }}</h2>
    <p class="lead">{{ leftoverLine }}</p>

    <ul v-if="reports.length" class="pt-panel">
      <li v-for="report in reports" :key="report.programId" class="pt-divided" :data-tone="tone(report.status)">
        <strong>{{ report.programName }}</strong>
        <span>
          {{ t(`uninstaller.summary.status.${report.status}`) }}
          <small v-if="report.restorePoint !== 'notRequested'">
            {{ t(`uninstaller.summary.restorePoint.${report.restorePoint}`) }}
          </small>
        </span>
      </li>
    </ul>
    <ul v-else-if="scannedPrograms.length > 1" class="pt-panel">
      <li v-for="program in scannedPrograms" :key="program.id" class="pt-divided" data-tone="ok">
        <strong>{{ program.name }}</strong>
        <span>{{ cleanResult ? t('uninstaller.summary.leftoversCleaned') : t('uninstaller.summary.leftoversKept') }}</span>
      </li>
    </ul>

    <template v-if="cleanResult">
      <p v-if="cleanResult.pendingRebootCount" class="pt-notice" data-tone="warning">
        {{ t('uninstaller.summary.pendingReboot', { count: cleanResult.pendingRebootCount }, cleanResult.pendingRebootCount) }}
      </p>
      <p v-if="cleanResult.skippedNeedAdminCount" class="pt-notice" data-tone="warning">
        {{ t('uninstaller.summary.skippedAdmin', { count: cleanResult.skippedNeedAdminCount }, cleanResult.skippedNeedAdminCount) }}
      </p>
      <p v-if="cleanResult.failedCount" class="pt-notice" data-tone="danger">
        {{ t('uninstaller.summary.failed', { count: cleanResult.failedCount }, cleanResult.failedCount) }}
      </p>
      <p v-if="cleanResult.registryBackupSaved" class="pt-note">
        {{ t('uninstaller.summary.backupSaved') }}
        <button type="button" class="pt-link" @click="emit('openBackups')">
          {{ t('uninstaller.summary.openBackups') }}
        </button>
      </p>
    </template>

    <div>
      <button type="button" class="pt-btn pt-btn-primary" @click="emit('done')">
        {{ t('uninstaller.summary.done') }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.summary {
  display: flex;
  max-width: 760px;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow: auto;
  padding-bottom: 20px;
}
h2 {
  margin: 0;
  font-size: var(--text-heading);
  line-height: 1.2;
}
.lead {
  margin: -8px 0 0;
  color: var(--muted-foreground);
  font-size: var(--text-body);
}
ul {
  flex: none;
  margin: 0;
  padding: 0;
  list-style: none;
}
li {
  display: grid;
  min-height: 42px;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  align-items: center;
  gap: 16px;
  padding: 8px 14px;
  font-size: var(--text-body);
}
li strong {
  font-weight: 600;
}
li small {
  display: block;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
li[data-tone='warn'] > span {
  color: var(--reclaim-ink);
}
li[data-tone='bad'] > span {
  color: var(--destructive-ink);
}
</style>
