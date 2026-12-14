import { describe, expect, it } from 'vitest';
import {
  FLAT_NAV_PAGES,
  MODULES,
  TOP_MOD_KEYS,
  migrateTabForModule,
  modState,
  resetUiStateToDefaults,
  resolveNavPage,
} from '../ui/js/core/state.js';
import { firstEnabledModule } from '../ui/js/core/settings-store.js';

describe('nexus 4-module state & phone-link structure', () => {
  it('exposes exactly 4 top-level sidebar modules with voice and scrcpy off by default', () => {
    expect(TOP_MOD_KEYS).toEqual(['voice', 'search', 'companion', 'scrcpy']);
    expect(MODULES.voice.defaultOn).toBe(false);
    expect(MODULES.search.defaultOn).toBe(true);
    expect(MODULES.companion.defaultOn).toBe(true);
    expect(MODULES.scrcpy.defaultOn).toBe(false);
    expect(MODULES.voice.tabs.map(([id]) => id)).toEqual([
      'home',
      'voice',
      'commands',
      'system',
    ]);
    expect(MODULES.voice.tabs.some(([id]) => id === 'ai')).toBe(false);
    expect(MODULES.companion.tabs.map(([id]) => id)).toEqual([
      'pairing',
      'features',
      'system',
    ]);
    expect(MODULES.scrcpy.name).toBe('Screen Mirror');
    expect('gamepad' in modState).toBe(false);
    expect('ai' in modState).toBe(false);
  });

  it('restores default module states cleanly on reset', () => {
    modState.voice.enabled = true;
    modState.scrcpy.enabled = true;
    modState.search.enabled = false;
    resetUiStateToDefaults();

    expect(modState.voice.enabled).toBe(false);
    expect(modState.scrcpy.enabled).toBe(false);
    expect(modState.search.enabled).toBe(true);
    expect(modState.companion.enabled).toBe(true);
    expect(firstEnabledModule(modState)).toBe('search');
  });

  it('migrates removed ai and gamepad persisted tabs to valid defaults', () => {
    expect(migrateTabForModule('voice', 'voice', 'ai')).toBe('home');
    expect(migrateTabForModule('companion', 'companion', 'gamepad')).toBe('pairing');
    expect(migrateTabForModule('voice', 'gamepad', 'mapping')).toBe('home');
    expect(migrateTabForModule('voice', 'voice', 'commands')).toBe('commands');
  });

  it('maps flat sidebar pages and legacy settings tabs to single-level navigation targets', () => {
    expect(FLAT_NAV_PAGES).toEqual([
      'voice',
      'commands',
      'search',
      'companion',
      'scrcpy',
      'system',
      'about',
    ]);
    expect(resolveNavPage('settings', 'about')).toBe('about');
    expect(resolveNavPage('settings', 'general')).toBe('system');
    expect(resolveNavPage('voice', 'commands')).toBe('commands');
    expect(resolveNavPage('voice', 'home')).toBe('voice');
    expect(resolveNavPage('unknown-legacy-tab')).toBe('search');
  });
});
