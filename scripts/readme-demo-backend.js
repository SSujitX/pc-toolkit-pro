// Sample data for the README screenshots. Injected into the page before the app starts, in place
// of the Rust backend, so no real program list, path or user name can end up in a published image.
(() => {
  const MB = 1024 ** 2;
  const GB = 1024 ** 3;
  const callbacks = new Map();
  const listeners = new Map();
  let nextId = 1;

  /** Commands the app called without sample data; the capture script fails when this is not empty. */
  const missing = new Set();
  let releaseCareScan = () => {};
  window.__demo = { missing, finishCareScan: () => releaseCareScan() };

  function emit(event, payload) {
    for (const [id, listener] of listeners) {
      if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload });
    }
  }

  const memory = { total: 31.9 * GB, used: 17.4 * GB };
  const monitorSnapshot = {
    cpu: 23, memoryPercent: 54.4, memoryUsed: memory.used, memoryTotal: memory.total,
    diskPercent: 78.4, diskUsed: 729.7 * GB, diskTotal: 930.8 * GB, uptimeSeconds: 27_132,
    osLabel: 'Windows 11 Pro 24H2', gpuAvailable: true, gpuUtilization: 41,
    gpuMemoryUsed: 3.2 * GB, gpuMemoryTotal: 12 * GB, gpuTemperature: 52,
  };
  const memoryStats = {
    physicalTotal: memory.total, physicalAvail: memory.total - memory.used, physicalUsed: memory.used, physicalLoadPercent: 54,
    virtualTotal: 36.9 * GB, virtualAvail: 15.2 * GB, virtualUsed: 21.7 * GB, virtualLoadPercent: 58,
  };
  const memorySettings = {
    areas: {
      workingSet: true, systemFileCache: true, modifiedPageList: true, standbyList: true,
      standbyListLowPriority: false, combinedPageList: true, registryCache: true, modifiedFileCache: true,
    },
    autoIntervalMinutes: 30, autoFreeBelowPercent: 15,
  };

  // --- Deep Cleanup ---
  const rule = (id, group, bytes, itemCount, extra = {}) => ({
    id, group, nameKey: `deepCleaner.rules.${id}`, detailKey: `deepCleaner.rules.${id}Detail`, risk: 'safe',
    bytes, itemCount, recommended: true, selected: true, status: 'found', relatedProcesses: [], runningProcesses: [],
    requiresElevation: false, needsAdmin: false, limited: false, refusedRoots: 0, ...extra,
  });
  const keep = { recommended: false, selected: false };
  const deepRules = [
    rule('userTemp', 'system', 2.3 * GB, 4120),
    rule('directxShaderCache', 'system', 640 * MB, 912),
    rule('thumbnailCache', 'system', 94 * MB, 18),
    rule('windowsUpdateCleanup', 'system', 1.4 * GB, 388, { ...keep, requiresElevation: true }),
    rule('recycleBin', 'system', 812 * MB, 63, { ...keep, risk: 'recoverable' }),
    rule('previousInstallations', 'system', 14.2 * GB, 1, { ...keep, risk: 'recoverable', requiresElevation: true }),
    rule('spotifyCache', 'application', 1.1 * GB, 4010),
    rule('steamCache', 'application', 188 * MB, 640),
    rule('chromeCache', 'browser', 1.2 * GB, 9801),
    rule('edgeCache', 'browser', 330 * MB, 2210),
    rule('cargoCache', 'development', 3.6 * GB, 18_044),
    rule('npmCache', 'development', 2.8 * GB, 22_100),
    rule('pipCache', 'development', 520 * MB, 801),
    rule('project', 'projects', 6.2 * GB, 2, { ...keep, displayName: 'storefront', pathHint: '~\\code\\storefront', tags: ['node'], artifacts: ['node_modules', 'dist'] }),
    rule('model', 'ai', 4.7 * GB, 1, { ...keep, risk: 'recoverable', displayName: 'llama3.1:8b', pathHint: '~\\.ollama\\models', tags: ['ollama'] }),
  ];

  // --- Uninstaller ---
  const program = {
    id: 'demo', name: 'Photo Studio', publisher: 'Example Software', version: '5.2.0', installDate: '2026-03-11', sizeBytes: 612 * MB,
    installLocation: '', source: 'desktop', installerKind: 'inno', machineWide: true, quietSupported: true, isRuntime: false, registryPath: null,
  };
  const leftover = (id, kind, location, bytes, extra = {}) => ({
    id, kind, location, detail: null, bytes, confidence: 'high', requiresAdmin: false, selected: true, userData: false, ...extra,
  });
  const leftovers = {
    scanId: 'demo', programId: program.id, programName: program.name, totalBytes: 0, isAdmin: true,
    items: [
      leftover('1', 'folder', 'C:\\Users\\User\\AppData\\Local\\Photo Studio\\Cache', 418 * MB),
      leftover('2', 'folder', 'C:\\ProgramData\\Photo Studio', 36 * MB),
      leftover('3', 'folder', 'C:\\Users\\User\\AppData\\Roaming\\Photo Studio', 74 * MB, { selected: false, userData: true }),
      leftover('4', 'folder', 'C:\\Users\\User\\.photostudio', 5 * MB, { selected: false, userData: true, confidence: 'medium' }),
      leftover('5', 'registryKey', 'HKCU\\Software\\Example Software\\Photo Studio', 0),
      leftover('6', 'registryKey', 'HKLM\\SOFTWARE\\Example Software\\Photo Studio', 0),
      leftover('7', 'shortcut', 'C:\\Users\\User\\Desktop\\Photo Studio.lnk', 2048),
    ],
  };
  leftovers.totalBytes = leftovers.items.reduce((sum, item) => sum + item.bytes, 0);

  // --- PC Care ---
  const careItem = (id, category, extra) => ({
    id, category, titleKey: null, title: null, params: {}, detailKey: null, detail: null, location: null, bytes: null,
    count: 1, risk: 'safe', selected: true, fixable: true, needsAdmin: false, action: null, ...extra,
  });
  const review = { risk: 'review', selected: false };
  const careItems = {
    privacy: [
      careItem('recent', 'privacy', { ...review, titleKey: 'care.privacy.recentItems', detailKey: 'care.privacy.recentItemsDetail', count: 48, bytes: 90_000 }),
      careItem('history', 'privacy', { ...review, titleKey: 'care.privacy.browser.history', detailKey: 'care.privacy.browser.historyDetail', params: { browser: 'Edge', profile: 'Default' }, bytes: 38 * MB }),
    ],
    junk: [
      careItem('temp', 'junk', { titleKey: 'deepCleaner.rules.userTemp', detailKey: 'deepCleaner.rules.userTempDetail', bytes: 2.3 * GB, count: 4120 }),
      careItem('shaders', 'junk', { titleKey: 'deepCleaner.rules.directxShaderCache', detailKey: 'deepCleaner.rules.directxShaderCacheDetail', bytes: 640 * MB, count: 912 }),
    ],
    shortcuts: [careItem('shortcut', 'shortcuts', { title: 'Old Game', detailKey: 'care.shortcuts.missingTarget.desktop' })],
    registry: [],
    startup: [careItem('startup', 'startup', { ...review, title: 'Example Updater', detailKey: 'care.startup.items.enabled.high', params: { seconds: '2.4' } })],
    security: [careItem('extensions', 'security', { titleKey: 'care.security.checks.showFileExtensions.title', detailKey: 'care.security.checks.showFileExtensions.detail' })],
    protection: [], windowsUpdate: [], software: [], diskHealth: [], diskOptimize: [],
  };
  const careState = (category) => (careItems[category].length ? 'issues' : 'clean');

  async function scanCare({ categories }) {
    const running = 5;
    emit('care-progress', {
      phase: 'scanning', percent: 47, currentCategory: categories[running], currentText: 'Network sharing', elapsedMs: 3200,
      categories: categories.map((category, index) => ({
        category,
        status: index < running ? 'done' : index === running ? 'running' : 'queued',
        state: index < running ? careState(category) : null,
        count: index < running ? careItems[category].length : 0,
        elapsedMs: 600,
      })),
    });
    await new Promise((resolve) => { releaseCareScan = resolve; });
    return {
      scanId: 'demo', isAdmin: true, stopped: false, startedAtMs: Date.now(), elapsedMs: 6800,
      categories: categories.map((category) => ({ category, items: careItems[category], state: careState(category), reason: null, elapsedMs: 600 })),
    };
  }

  // --- Startup manager ---
  const startupItem = (id, name, publisher, source, impact, extra = {}) => ({
    id, name, entryName: name, publisher, description: null, command: '', targetPath: null, source, scope: 'user', state: 'enabled',
    serviceStart: null, isMicrosoft: false, requiresAdmin: false, canToggle: true, canDelay: true, canDelete: false, broken: false,
    isNew: false, impact, impactMs: null, disabledAtMs: null, delaySeconds: null, ...extra,
  });
  const startupItems = [
    startupItem('1', 'Example Updater', 'Example Software', 'run', 'high', { impactMs: 2400 }),
    startupItem('2', 'Chat Desktop', 'Sample Labs', 'run', 'medium', { impactMs: 1100 }),
    startupItem('3', 'Cloud Notes', 'Demo Apps', 'startupFolder', 'low', { isNew: true, impactMs: 300 }),
    startupItem('4', 'Printer Helper', 'Sample Hardware', 'service', 'notFlagged', { scope: 'machine', requiresAdmin: true, serviceStart: 'automatic' }),
    startupItem('5', 'Backup Agent', 'Demo Backup', 'scheduledTask', 'low', { state: 'delayed', delaySeconds: 120 }),
    startupItem('6', 'Old Game Launcher', null, 'run', 'unknown', { broken: true, canDelete: true }),
    startupItem('7', 'Music Player', 'Sample Labs', 'packagedApp', 'notFlagged', { state: 'disabled', canDelay: false }),
  ];

  // --- Activity History (the texts are the ones Core writes) ---
  const HOUR = 3_600_000;
  const record = (id, category, title, summary, hoursAgo, extra = {}) => ({
    id, category, titleKey: `history.titles.${title}`, summary, startedAtMs: Date.now() - hoursAgo * HOUR - 42_000,
    finishedAtMs: Date.now() - hoursAgo * HOUR, outcome: 'completed', plannedBytes: null, resultBytes: null, selectedItemCount: 0,
    affectedItemCount: 0, failedItemCount: 0, detailLines: [], domain: category, action: '', success: true, detail: null, createdAt: '', ...extra,
  });
  const historyRecords = [
    record('1', 'memoryCleaner', 'memoryCleaner', 'Ran on schedule', 0.4, { resultBytes: 2.2 * GB, selectedItemCount: 7, affectedItemCount: 7 }),
    record('2', 'inputLock', 'inputLock', 'Locked for 12 min 5 sec, 41 blocked', 1.2),
    record('3', 'mouseJiggler', 'mouseJiggler', 'Ran for 2 h 3 min, 184 moves', 1.6),
    record('4', 'deepCleaner', 'deepCleaner', '9 items selected, 12041 files removed', 25, { outcome: 'completedWithWarnings', resultBytes: 4.1 * GB, selectedItemCount: 9, affectedItemCount: 12_041, failedItemCount: 38 }),
    record('5', 'care', 'careFix', '5 fixed', 26, { resultBytes: 2.9 * GB, selectedItemCount: 5, affectedItemCount: 5 }),
    record('6', 'care', 'care', 'Checked 11 areas, found 7 items', 26.1, { plannedBytes: 3 * GB, selectedItemCount: 11 }),
    record('7', 'uninstaller', 'uninstallerCleanup', 'Photo Studio: 5 removed', 49, { plannedBytes: 454 * MB, resultBytes: 454 * MB, selectedItemCount: 5, affectedItemCount: 5 }),
    record('8', 'uninstaller', 'uninstaller', 'Photo Studio: uninstalled', 49.1, { plannedBytes: 612 * MB, resultBytes: 612 * MB, selectedItemCount: 1, affectedItemCount: 1 }),
    record('9', 'power', 'scheduleShutdown', 'Set to shut down after 45 min 0 sec', 51, { selectedItemCount: 1, affectedItemCount: 1 }),
  ];

  // --- Information ---
  const systemReport = {
    uptime: '0d 7h 32m', cpuName: 'AMD Ryzen 7 7700X 8-Core Processor', cpuCores: 8, cpuThreads: 16, cpuUsage: monitorSnapshot.cpu,
    cpuFrequency: '4500 MHz', cpuCache: 'L3 32 MB', cpuSocket: 'AM5',
    memoryTotal: memory.total, memoryUsed: memory.used, memoryAvailable: memory.total - memory.used, memoryPercent: 54.4,
    ramName: 'DDR5 Dual Channel', ramType: 'DDR5', ramSpeed: '6000 MT/s', ramSlotsUsed: '2 of 4', memorySlotsTotal: '4', maxMemoryCapacity: '128 GB',
    diskTotal: monitorSnapshot.diskTotal, diskUsed: monitorSnapshot.diskUsed, diskFree: monitorSnapshot.diskTotal - monitorSnapshot.diskUsed,
    diskPercent: monitorSnapshot.diskPercent, diskDevice: 'NVMe SSD (C:)', diskType: 'NVMe SSD', storageDevices: ['NVMe SSD 1 TB', 'SATA SSD 2 TB'],
    gpuName: 'NVIDIA GeForce RTX 4070', gpuUsage: monitorSnapshot.gpuUtilization, gpuMemoryUsed: monitorSnapshot.gpuMemoryUsed,
    gpuMemoryTotal: monitorSnapshot.gpuMemoryTotal, gpuTemperature: monitorSnapshot.gpuTemperature, monitors: ['27-inch 2560x1440 @ 165 Hz'],
    motherboardProduct: 'B650 Sample Board', motherboardManufacturer: 'Example', motherboardVersion: '1.0', motherboard: 'Example B650 Sample Board',
    chipset: 'AMD B650', bios: 'UEFI', biosVersion: 'F20', biosManufacturer: 'Example', biosDate: '2026-02-10', systemModel: 'Desktop PC',
    osEdition: 'Windows 11 Pro', osVersion: '24H2', osBuild: '26100', osExperience: '', hostname: 'DESKTOP-DEMO', username: 'User',
    powerSupplyName: '', powerPlan: 'Balanced', powerSupplies: [], batteries: [], acLineStatus: 'Online', copyText: '',
  };

  // --- Tools ---
  const inputLock = {
    settings: { hotkeyEnabled: true, shortcut: { ctrl: true, alt: true, shift: true, key: 'KeyL' }, unlockWord: 'sesame', lockWithWord: true, blockKeyboard: true, blockMouseButtons: true, freezePointer: false },
    locked: false, hotkey: 'ready', word: 'ready', available: true, elevated: true,
  };
  const jiggler = {
    settings: { style: 'natural', intervalMinSecs: 20, intervalMaxSecs: 60, distanceMinPx: 80, distanceMaxPx: 400, speed: 'normal', returnToStart: false, scroll: true, scrollNotches: 2, onlyWhenIdle: true, idleSecs: 30, keepAwake: true, stopAfterMinutes: 0 },
    status: { running: true, phase: 'waiting', startedAtMs: Date.now() - 38 * 60_000, nextMoveAtMs: Date.now() + 45_000, stopAtMs: null, moveCount: 52, lastIssue: null, stopReason: null },
    limits: { intervalSecs: [1, 3600], distancePx: [5, 1500], idleSecs: [1, 3600], scrollNotches: [1, 10], stopAfterMinutesMax: 1440 },
    elevated: true,
  };

  const commands = {
    get_monitor_snapshot: () => monitorSnapshot,
    get_memory_stats: () => memoryStats,
    get_memory_cleaner_settings: () => memorySettings,
    set_memory_cleaner_settings: ({ settings }) => settings,
    get_elevation_status: () => ({ elevated: true }),
    scan_deep_cleanup: () => ({ scanId: 1, rules: deepRules, groups: ['system', 'application', 'browser', 'development', 'projects', 'ai'], isAdmin: true }),
    list_deep_cleanup_drives_command: () => [{ letter: 'C', label: 'Windows', totalBytes: monitorSnapshot.diskTotal, freeBytes: monitorSnapshot.diskTotal - monitorSnapshot.diskUsed, system: true, selected: true }],
    list_installed_programs: () => ({ programs: [program], isAdmin: true, storeUnavailable: false, removedElsewhere: [] }),
    get_program_icons_command: ({ request }) => request.programIds.map((id) => ({ id, dataUrl: null })),
    preview_program_related_data: () => ({ programId: program.id, totalBytes: 0, items: [] }),
    uninstall_program_command: () => ({ programId: program.id, programName: program.name, status: 'completed', exitCode: 0, restorePoint: 'notRequested', leftovers }),
    scan_care: scanCare,
    list_care_undo_records: () => [],
    get_input_lock_state: () => inputLock,
    get_mouse_jiggler_state: () => jiggler,
    get_update_preferences: () => ({ autoCheck: true, skippedVersion: null }),
    get_app_update_notice: () => ({ revision: 1, version: null }),
    get_history_settings: () => ({ maxRecords: 100 }),
    list_history: () => historyRecords,
    list_startup_items_command: () => ({
      items: startupItems, isAdmin: true, hiddenMicrosoftCount: 212,
      boot: { access: 'available', lastBootMs: 21_400, lastBootAtMs: Date.now() - monitorSnapshot.uptimeSeconds * 1000, bootsRecorded: 12 },
    }),
    get_startup_icons_command: ({ request }) => request.ids.map((id) => ({ id, dataUrl: null })),
    get_system_information: () => systemReport,
    schedule_shutdown: () => null,
    show_main_window: () => null,
  };
  const plugins = {
    'plugin:event|listen': ({ event, handler }) => {
      const id = nextId++;
      listeners.set(id, { event, handler });
      return id;
    },
    'plugin:event|unlisten': ({ eventId }) => void listeners.delete(eventId),
    'plugin:menu|new': () => [nextId++, `demo-${nextId}`],
    'plugin:app|version': () => null,
  };

  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback: (callback) => {
      const id = nextId++;
      callbacks.set(id, callback);
      return id;
    },
    unregisterCallback: (id) => callbacks.delete(id),
    convertFileSrc: (path) => path,
    invoke: async (command, args = {}) => {
      const handler = commands[command] ?? plugins[command];
      if (handler) return structuredClone(await handler(args));
      if (!command.startsWith('plugin:')) missing.add(command);
      return command.startsWith('plugin:') && !command.includes('|is_') ? 1 : null;
    },
  };
})();
