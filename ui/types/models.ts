export type TopModuleKey = 'voice' | 'search' | 'companion' | 'scrcpy';
export type NavModuleKey = TopModuleKey | 'commands' | 'system' | 'about' | 'settings';
export type NavPageKey = TopModuleKey | 'commands' | 'system' | 'about';
export type ThemeMode = 'dark' | 'light' | 'system';

export interface ModuleState {
  enabled: boolean;
}

export interface ModuleMeta {
  name: string;
  sub: string;
  defaultOn: boolean;
  tabs: ReadonlyArray<readonly [string, string]>;
}

export interface CircleSearchConfig {
  on_screen_trigger: boolean;
  hotkey: string;
  default_action: 'ask' | 'ocr' | 'translate' | 'lens';
  target_lang: string;
  translate_mode: 'in_place' | 'google_web';
}

export interface CompanionConfig {
  paired?: boolean;
  paired_device_name?: string;
  paired_device: string | null;
  auth_token: string | null;
  pairing_code: string | null;
  pairing_url?: string;
  share_save_dir?: string | null;
  voice_relay: boolean;
  touchpad: boolean;
  keyboard_relay: boolean;
  remote_terminal: boolean;
  island_animation: boolean;
  sensitivity: number;
}

export interface AuraSettingsPayload {
  wake_word: string;
  voice_animations: boolean;
  island_animations: boolean;
  show_on_island: boolean;
  launch_at_login: boolean;
  auto_updater: boolean;
  modules: Record<TopModuleKey, ModuleState>;
  circle_search: CircleSearchConfig;
  companion: CompanionConfig;
}

export interface UiPrefs {
  theme: ThemeMode;
  lastModule: NavModuleKey;
  lastTab: string;
}

export interface ScrcpyPrefs {
  res: '720' | '1080' | 'orig';
  bitrate: '4' | '8' | '16';
  fps: '60' | '120';
  screenOff: boolean;
  audioEnabled: boolean;
  audioBuf: '40' | '120' | '250';
  audioCodec: 'auto' | 'opus' | 'aac';
  audioDup: boolean;
}

export interface AdbDevice {
  serial: string;
  state: string;
  model?: string;
  is_wireless?: boolean;
}

export interface SavedWirelessDevice {
  ip: string;
  port: number;
  model?: string;
  auto_reconnect?: boolean;
}

export interface CircleOverlayInitInfo {
  width: number;
  height: number;
  default_action: string;
  target_lang: string;
  translate_mode: string;
}

export interface PhysicalBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface CssBox {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface TranslateLine {
  x: number;
  y: number;
  width: number;
  height: number;
  source_text: string;
  translated_text: string;
  bg_color?: string;
  fg_color?: string;
}

export interface NexusEventMap {
  'module:toggled': { module: TopModuleKey; enabled: boolean };
  'module:changed': { module: NavModuleKey; tab: string; prevModule: NavModuleKey };
  'tab:changed': { module: NavModuleKey; tab: string; prevTab: string };
  'settings:sync': undefined;
  'settings:saved': { modules: Record<TopModuleKey, ModuleState> };
  'companion:pairing-changed': { paired: boolean };
}
