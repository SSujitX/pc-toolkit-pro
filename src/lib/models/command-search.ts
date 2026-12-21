import { QUICK_ACTION_GROUPS, type QuickActionId } from '@/lib/models/actions';
import {
  PAGE_IDS,
  PRIMARY_NAV_GROUPS,
  SECONDARY_NAV,
  type PageId,
} from '@/lib/models/application-shell';

/** A place inside a page that the search can open directly (today: the Care Startup tab). */
export type PageSectionId = 'startup';

/** Things the search can do without leaving the current page. None of them is destructive. */
export type SearchCommandId =
  | 'cleanMemory'
  | 'startJiggler'
  | 'stopJiggler'
  | 'checkUpdates'
  | 'openDataFolder'
  | 'themeLight'
  | 'themeDark'
  | 'themeSystem';

export type SearchTarget =
  | { kind: 'page'; page: PageId; section?: PageSectionId }
  | { kind: 'command'; command: SearchCommandId }
  | { kind: 'windowsTool'; tool: QuickActionId };

export type SearchGroupId = 'pages' | 'features' | 'commands' | 'windowsTools';

/** Display order of the result groups. */
export const SEARCH_GROUPS: readonly SearchGroupId[] = ['pages', 'features', 'commands', 'windowsTools'];

export interface SearchEntry {
  /** Stable id, also stored in the recent list. */
  id: string;
  group: SearchGroupId;
  titleKey: string;
  /** Optional locale key with extra words to match (never shown). */
  keywordsKey: string;
  target: SearchTarget;
}

/**
 * Features that live inside a page. They open their page; anything that deletes, locks or
 * powers off stays behind that page's own confirmation instead of running from the search.
 */
const FEATURES: readonly { id: string; page: PageId; section?: PageSectionId }[] = [
  { id: 'tempFiles', page: PAGE_IDS.cleaner },
  { id: 'recycleBin', page: PAGE_IDS.cleaner },
  { id: 'appCaches', page: PAGE_IDS.deepCleaner },
  { id: 'projectArtifacts', page: PAGE_IDS.deepCleaner },
  { id: 'memoryAutoClean', page: PAGE_IDS.memoryCleaner },
  { id: 'careScan', page: PAGE_IDS.care },
  { id: 'startupManager', page: PAGE_IDS.care, section: 'startup' },
  { id: 'uninstallProgram', page: PAGE_IDS.uninstaller },
  { id: 'quickActions', page: PAGE_IDS.monitor },
  { id: 'powerActions', page: PAGE_IDS.power },
  { id: 'scheduledShutdown', page: PAGE_IDS.power },
  { id: 'lockInput', page: PAGE_IDS.inputLock },
  { id: 'unlockShortcut', page: PAGE_IDS.inputLock },
  { id: 'hardwareReport', page: PAGE_IDS.information },
  { id: 'startWithWindows', page: PAGE_IDS.settings },
  { id: 'runAsAdmin', page: PAGE_IDS.settings },
  { id: 'theme', page: PAGE_IDS.settings },
  { id: 'historyLimit', page: PAGE_IDS.settings },
];

const COMMANDS: readonly SearchCommandId[] = [
  'cleanMemory',
  'startJiggler',
  'stopJiggler',
  'checkUpdates',
  'openDataFolder',
  'themeLight',
  'themeDark',
  'themeSystem',
];

/** Everything the search knows, in the order shown when nothing is typed. */
export const SEARCH_ENTRIES: readonly SearchEntry[] = [
  ...[...PRIMARY_NAV_GROUPS.flatMap((group) => group.items), ...SECONDARY_NAV].map(
    (item): SearchEntry => ({
      id: `page:${item.id}`,
      group: 'pages',
      titleKey: `navigation.${item.id}`,
      keywordsKey: `search.keywords.pages.${item.id}`,
      target: { kind: 'page', page: item.id },
    })
  ),
  ...FEATURES.map(
    (feature): SearchEntry => ({
      id: `feature:${feature.id}`,
      group: 'features',
      titleKey: `search.features.${feature.id}`,
      keywordsKey: `search.keywords.features.${feature.id}`,
      target: { kind: 'page', page: feature.page, section: feature.section },
    })
  ),
  ...COMMANDS.map(
    (command): SearchEntry => ({
      id: `command:${command}`,
      group: 'commands',
      titleKey: `search.commands.${command}`,
      keywordsKey: `search.keywords.commands.${command}`,
      target: { kind: 'command', command },
    })
  ),
  ...QUICK_ACTION_GROUPS.flatMap((group) => group.actions).map(
    (tool): SearchEntry => ({
      id: `tool:${tool}`,
      group: 'windowsTools',
      titleKey: `actions.${tool}`,
      keywordsKey: `search.keywords.tools.${tool}`,
      target: { kind: 'windowsTool', tool },
    })
  ),
];

/** How many recently opened entries are remembered and offered first. */
export const SEARCH_RECENT_LIMIT = 5;
