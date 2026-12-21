<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import PtMiddleEllipsis from '@/components/custom/pt-middle-ellipsis.vue';
import { formatBytes } from '@/lib/utils/format';
import {
  LEFTOVER_GROUPS,
  leftoverGroup,
  type LeftoverGroup,
  type LeftoverItem,
  type LeftoverScan,
} from '@/lib/models/uninstaller';

const props = defineProps<{
  scans: LeftoverScan[];
  forced: boolean;
  isAdmin: boolean;
  selectedCount: number;
  selectedBytes: number;
  needsAdmin: boolean;
}>();

const emit = defineEmits<{
  toggle: [scanId: string, itemId: string, selected: boolean];
  selectGroup: [group: LeftoverGroup | 'all', selected: boolean];
  clean: [];
  skip: [];
  restartAdmin: [];
}>();

const { t } = useI18n();
const activeGroup = ref<LeftoverGroup | 'all'>('all');
const confirmOpen = ref(false);

const allItems = computed(() => props.scans.flatMap((s) => s.items));
const totalBytes = computed(() => allItems.value.reduce((n, i) => n + i.bytes, 0));

const groupTabs = computed(() => {
  const tabs = LEFTOVER_GROUPS.map((group) => ({
    id: group as LeftoverGroup | 'all',
    label: t(`uninstaller.leftovers.groups.${group}`),
    count: allItems.value.filter((i) => leftoverGroup(i.kind) === group).length,
  })).filter((tab) => tab.count > 0);
  return [{ id: 'all' as const, label: t('uninstaller.filters.all'), count: allItems.value.length }, ...tabs];
});

watch(
  () => groupTabs.value.map((g) => g.id).join(','),
  () => {
    if (!groupTabs.value.some((g) => g.id === activeGroup.value)) activeGroup.value = 'all';
  }
);

function inGroup(item: LeftoverItem): boolean {
  return activeGroup.value === 'all' || leftoverGroup(item.kind) === activeGroup.value;
}

const sections = computed(() =>
  props.scans
    .map((scan) => ({
      scan,
      items: scan.items.filter(inGroup),
    }))
    .filter((section) => section.items.length > 0)
);

const groupItems = computed(() => allItems.value.filter(inGroup));
const groupAllSelected = computed(
  () => groupItems.value.length > 0 && groupItems.value.every((i) => i.selected)
);

const heading = computed(() => {
  const params = { count: allItems.value.length, size: formatBytes(totalBytes.value) };
  if (totalBytes.value === 0) return t('uninstaller.leftovers.titleNoSize', params, params.count);
  return t('uninstaller.leftovers.title', params, params.count);
});

/** Startup entries are identified by their value name; everything else by its location. */
function itemLabel(item: LeftoverItem): string {
  return item.kind === 'startupEntry' && item.detail ? item.detail : item.location;
}

function itemDetail(item: LeftoverItem): string | null {
  if (item.kind === 'startupEntry') return item.location;
  return item.detail;
}
</script>

<template>
  <div class="review">
    <header>
      <h2>{{ heading }}</h2>
      <p>{{ forced ? t('uninstaller.leftovers.forcedBody') : t('uninstaller.leftovers.body') }}</p>
    </header>

    <div class="toolbar">
      <nav class="pt-filters" role="tablist">
        <button
          v-for="tab in groupTabs"
          :key="tab.id"
          type="button"
          role="tab"
          class="pt-filter"
          :aria-selected="activeGroup === tab.id"
          @click="activeGroup = tab.id"
        >
          {{ tab.label }}
          <span class="pt-filter-count">{{ tab.count }}</span>
        </button>
      </nav>
      <button type="button" class="pt-link" @click="emit('selectGroup', activeGroup, !groupAllSelected)">
        {{ groupAllSelected ? t('uninstaller.leftovers.deselectAll') : t('uninstaller.leftovers.selectAll') }}
      </button>
    </div>

    <div class="list pt-panel">
      <section v-for="section in sections" :key="section.scan.scanId">
        <h3 v-if="scans.length > 1">{{ section.scan.programName }}</h3>
        <ul>
          <li v-for="item in section.items" :key="`${section.scan.scanId}:${item.id}`">
            <label>
              <input
                type="checkbox"
                :checked="item.selected"
                @change="emit('toggle', section.scan.scanId, item.id, !item.selected)"
              />
              <span class="kind">{{ t(`uninstaller.leftovers.kinds.${item.kind}`) }}</span>
              <span class="copy">
                <PtMiddleEllipsis class="pt-path" :text="itemLabel(item)" />
                <small v-if="itemDetail(item)" :title="itemDetail(item) ?? ''">{{ itemDetail(item) }}</small>
              </span>
              <span
                v-if="item.confidence === 'medium'"
                class="pt-tag"
                data-tone="warning"
                :title="t('uninstaller.leftovers.reviewHint')"
              >{{ t('uninstaller.leftovers.review') }}</span>
              <span
                v-if="item.userData"
                class="pt-tag"
                data-tone="warning"
                :title="t('uninstaller.leftovers.userDataHint')"
              >{{ t('uninstaller.leftovers.userData') }}</span>
              <span
                v-if="item.requiresAdmin && !isAdmin"
                class="pt-tag"
                :title="t('uninstaller.leftovers.adminHint')"
              >{{ t('uninstaller.leftovers.admin') }}</span>
              <span class="size">{{ item.bytes ? formatBytes(item.bytes) : '' }}</span>
            </label>
          </li>
        </ul>
      </section>
    </div>

    <p v-if="needsAdmin" class="pt-notice" data-tone="warning">
      {{ t('uninstaller.leftovers.adminNotice') }}
      <button type="button" class="pt-link" @click="emit('restartAdmin')">
        {{ t('uninstaller.leftovers.restartAdmin') }}
      </button>
    </p>

    <footer class="pt-action-bar">
      <button type="button" class="pt-btn" @click="emit('skip')">
        {{ t('uninstaller.leftovers.skip') }}
      </button>
      <span class="picked">{{ selectedBytes ? t('uninstaller.leftovers.footerSize', { size: formatBytes(selectedBytes) }) : '' }}</span>
      <button
        type="button"
        class="pt-btn pt-btn-primary"
        :disabled="selectedCount === 0"
        @click="confirmOpen = true"
      >
        {{ t('uninstaller.leftovers.delete', { count: selectedCount }, selectedCount) }}
      </button>
    </footer>

    <PtConfirmDialog
      v-model:open="confirmOpen"
      :title="t('uninstaller.leftovers.confirmTitle', { count: selectedCount }, selectedCount)"
      :message="t('uninstaller.leftovers.confirmBody')"
      :confirm-text="t('uninstaller.leftovers.confirmAction')"
      :cancel-text="t('common.cancel')"
      destructive
      @confirm="emit('clean')"
    />
  </div>
</template>

<style scoped>
.review {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 10px;
  padding-bottom: 14px;
}
header h2 {
  margin: 0;
  font-size: 1.5rem;
  line-height: 1.2;
}
header p {
  margin: 3px 0 0;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.toolbar {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
}
.toolbar .pt-link {
  flex: none;
}
.list {
  min-height: 0;
  flex: 1;
  overflow: auto;
}
.list h3 {
  position: sticky;
  z-index: 1;
  top: 0;
  margin: 0;
  padding: 9px 14px 7px;
  border-bottom: 1px solid var(--border);
  background: var(--card);
  font-size: 0.9375rem;
}
.list ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.list label {
  display: flex;
  min-height: 40px;
  align-items: center;
  gap: 12px;
  padding: 5px 14px;
  border-bottom: 1px solid color-mix(in oklab, var(--border) 60%, transparent);
  font-size: 0.8125rem;
  cursor: pointer;
}
.list label:hover {
  background: var(--surface-soft);
}
.kind {
  width: 104px;
  flex: none;
  color: var(--muted-foreground);
}
.copy {
  min-width: 0;
  flex: 1;
}
.copy .pt-path {
  font-size: 0.75rem;
}
.copy small {
  display: block;
  overflow: hidden;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.size {
  min-width: 70px;
  flex: none;
  font-variant-numeric: tabular-nums;
  font-weight: 600;
  text-align: right;
}
.pt-notice {
  flex: none;
}
.picked {
  flex: 1;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
  text-align: right;
}
</style>
