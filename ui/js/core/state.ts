import type {
  CircleSearchConfig,
  CompanionConfig,
  ModuleMeta,
  ModuleState,
  NavModuleKey,
  NavPageKey,
  ThemeMode,
  TopModuleKey,
  UiPrefs,
} from '../../types/models.js';

export const STORAGE_KEY = 'nexus-ui';

/** Canonical 4 top-level feature modules persisted in Rust `AuraSettings.modules`. */
export const MODULES: Record<TopModuleKey, ModuleMeta> = {
  voice: {
    name: 'Voice Command',
    sub: 'Voice',
    defaultOn: false,
    tabs: [
      ['home', 'Overview'],
      ['voice', 'Voice'],
      ['commands', 'Commands'],
      ['system', 'System'],
    ],
  },
  search: {
    name: 'Circle to Search',
    sub: 'Search',
    defaultOn: true,
    tabs: [
      ['overview', 'Overview'],
      ['config', 'Config'],
      ['system', 'System'],
    ],
  },
  companion: {
    name: 'Phone Link',
    sub: 'Mobile Companion',
    defaultOn: true,
    tabs: [
      ['pairing', 'Pairing'],
      ['features', 'Features'],
      ['system', 'System'],
    ],
  },
  scrcpy: {
    name: 'Screen Mirror',
    sub: 'USB / Wi-Fi',
    defaultOn: false,
    tabs: [
      ['connect', 'Connect'],
      ['config', 'Config'],
      ['system', 'System'],
    ],
  },
};

export const TOP_MOD_KEYS = Object.keys(MODULES) as TopModuleKey[];

export const FLAT_NAV_PAGES: readonly NavPageKey[] = [
  'voice',
  'commands',
  'search',
  'companion',
  'scrcpy',
  'system',
  'about',
];

export const DEFAULT_PREFS: Readonly<UiPrefs> = Object.freeze({
  theme: 'dark',
  lastModule: 'search',
  lastTab: 'overview',
});

function loadPrefsRaw(): Partial<UiPrefs> & { lastModule?: string } {
  try {
    return (JSON.parse(localStorage.getItem(STORAGE_KEY) || '{}') as Partial<UiPrefs>) || {};
  } catch {
    return {};
  }
}

export function migrateTabForModule(
  lastMod: NavModuleKey,
  rawLastMod: string | undefined,
  rawLastTab: string | undefined
): string {
  const tab = rawLastTab || 'home';
  if (rawLastMod === 'gamepad') return 'home';
  if (lastMod === 'companion' && tab === 'gamepad') return 'pairing';
  if (lastMod === 'voice' && tab === 'ai') return 'home';
  return tab;
}

export function resolveNavPage(key: NavModuleKey | string, tab?: string): NavPageKey {
  if (key === 'settings') return tab === 'about' ? 'about' : 'system';
  if (key === 'voice' && tab === 'commands') return 'commands';
  if ((FLAT_NAV_PAGES as readonly string[]).includes(key)) {
    return key as NavPageKey;
  }
  return 'search';
}

const rawPrefs = loadPrefsRaw();
const rawLastMod: string | undefined = rawPrefs.lastModule;
const migratedLastModule: NavPageKey = resolveNavPage(rawLastMod || 'search', rawPrefs.lastTab);
const migratedLastTab = migrateTabForModule(migratedLastModule, rawLastMod, rawPrefs.lastTab);

export const prefs: UiPrefs = {
  theme: (rawPrefs.theme as ThemeMode) || DEFAULT_PREFS.theme,
  lastModule: migratedLastModule,
  lastTab: migratedLastTab,
};

export function savePrefs(): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    /* ignore storage quota failures */
  }
}

/** Per-module enable state matching Rust `AuraSettings.modules`. */
export const modState: Record<TopModuleKey, ModuleState> = {
  voice: { enabled: MODULES.voice.defaultOn },
  search: { enabled: MODULES.search.defaultOn },
  companion: { enabled: MODULES.companion.defaultOn },
  scrcpy: { enabled: MODULES.scrcpy.defaultOn },
};

export const csState: CircleSearchConfig = {
  on_screen_trigger: false,
  hotkey: 'Ctrl+Shift+S',
  default_action: 'ask',
  target_lang: 'bn',
  translate_mode: 'in_place',
};

export const compState: CompanionConfig = {
  paired: false,
  paired_device_name: '',
  paired_device: null,
  auth_token: null,
  pairing_code: null,
  pairing_url: '',
  share_save_dir: null,
  voice_relay: true,
  touchpad: true,
  keyboard_relay: true,
  remote_terminal: false,
  island_animation: true,
  sensitivity: 1.2,
};

export const navState: { curModule: NavModuleKey; curTab: string } = {
  curModule: prefs.lastModule,
  curTab: prefs.lastTab || 'overview',
};

export function resetUiStateToDefaults(): void {
  for (const key of TOP_MOD_KEYS) {
    modState[key].enabled = MODULES[key].defaultOn;
  }

  csState.on_screen_trigger = false;
  csState.hotkey = 'Ctrl+Shift+S';
  csState.default_action = 'ask';
  csState.target_lang = 'bn';
  csState.translate_mode = 'in_place';

  compState.voice_relay = true;
  compState.touchpad = true;
  compState.keyboard_relay = true;
  compState.remote_terminal = false;
  compState.island_animation = true;
  compState.sensitivity = 1.2;

  prefs.theme = 'dark';
  savePrefs();
}
