import { describe, expect, it } from 'vitest';
import {
  MODULES,
  TOP_MOD_KEYS,
  applyModuleSelection,
  migrateTabForModule,
  modState,
  resetUiStateToDefaults,
  setupState,
} from '../ui/js/core/state.js';
import { firstEnabledModule } from '../ui/js/core/settings-store.js';

describe('nexus 4-module state & phone-link structure', () => {
  it('exposes exactly 4 top-level sidebar modules without removed ai or gamepad state', () => {
    expect(TOP_MOD_KEYS).toEqual(['voice', 'search', 'companion', 'scrcpy']);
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

  it('enables only chosen modules on first-run selection and disables unselected ones', () => {
    resetUiStateToDefaults();
    applyModuleSelection(['search']);

    expect(setupState.completed).toBe(true);
    expect(modState.search.enabled).toBe(true);
    expect(modState.voice.enabled).toBe(false);
    expect(modState.companion.enabled).toBe(false);
    expect(modState.scrcpy.enabled).toBe(false);
    expect(firstEnabledModule(modState)).toBe('search');
  });

  it('enables only companion and scrcpy when selected in setup', () => {
    applyModuleSelection(['companion', 'scrcpy']);
    expect(modState.companion.enabled).toBe(true);
    expect(modState.scrcpy.enabled).toBe(true);
    expect(modState.voice.enabled).toBe(false);
    expect(modState.search.enabled).toBe(false);
  });

  it('migrates removed ai and gamepad persisted tabs to valid defaults', () => {
    expect(migrateTabForModule('voice', 'voice', 'ai')).toBe('home');
    expect(migrateTabForModule('companion', 'companion', 'gamepad')).toBe('pairing');
    expect(migrateTabForModule('voice', 'gamepad', 'mapping')).toBe('home');
    expect(migrateTabForModule('voice', 'voice', 'commands')).toBe('commands');
  });
});
