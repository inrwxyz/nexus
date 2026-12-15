import type { AuraSettingsPayload, ModuleState, TopModuleKey } from '../../types/models.js';
import { $ } from './dom.js';
import { emit } from './bus.js';
import { invoke } from './tauri.js';
import { showToast } from './toast.js';
import {
  TOP_MOD_KEYS,
  compState,
  csState,
  modState,
} from './state.js';
import { applyModules, refreshDropdowns, showModule } from './navigation.js';

export function firstEnabledModule(modules: Partial<Record<TopModuleKey, ModuleState>>): TopModuleKey {
  return TOP_MOD_KEYS.find(k => Boolean(modules[k]?.enabled)) || 'search';
}

function applyLoadedSettings(data: Partial<AuraSettingsPayload> | null | undefined): void {
  if (!data) return;

  const selWake = $<HTMLSelectElement>('#sel-wakeword');
  const tAnim = $<HTMLInputElement>('#toggle-voice-anim');
  const tPill = $<HTMLInputElement>('#toggle-voice-pill');
  const tSysIsland = $<HTMLInputElement>('#toggle-sys-island');
  const tIsland = $<HTMLInputElement>('#toggle-island');
  const tStartup = $<HTMLInputElement>('#toggle-startup');
  const tUpdater = $<HTMLInputElement>('#toggle-updater');

  if (data.wake_word && selWake) {
    const valid = Array.from(selWake.options).some(o => o.value === data.wake_word);
    selWake.value = valid ? data.wake_word : 'nexus';
  }
  if (typeof data.voice_animations === 'boolean' && tAnim) tAnim.checked = data.voice_animations;
  if (typeof data.island_animations === 'boolean' && tSysIsland) {
    tSysIsland.checked = data.island_animations;
  }
  const sysIslandOn = tSysIsland ? tSysIsland.checked : true;
  const islandMode = Boolean(data.show_on_island) && sysIslandOn;
  if (tIsland) tIsland.checked = islandMode;
  if (tPill) tPill.checked = !islandMode;
  if (typeof data.launch_at_login === 'boolean' && tStartup) tStartup.checked = data.launch_at_login;
  if (typeof data.auto_updater === 'boolean' && tUpdater) tUpdater.checked = data.auto_updater;

  if (data.modules && typeof data.modules === 'object') {
    for (const key of TOP_MOD_KEYS) {
      const entry = data.modules[key];
      if (entry && typeof entry.enabled === 'boolean') {
        modState[key].enabled = entry.enabled;
      }
    }
  }

  if (data.circle_search && typeof data.circle_search === 'object') {
    Object.assign(csState, data.circle_search);
  }

  if (data.companion && typeof data.companion === 'object') {
    Object.assign(compState, data.companion);
    compState.paired = Boolean(data.companion.auth_token || data.companion.paired_device);
  }
}

export function syncAllUI(): void {
  refreshDropdowns();
  applyModules();
  emit('settings:sync');
}

export async function loadSettings(): Promise<void> {
  try {
    let data = await invoke<AuraSettingsPayload>('get_settings');
    if (!data) {
      const res = await fetch('/api/settings').catch(() => null);
      if (res?.ok) data = (await res.json()) as AuraSettingsPayload;
    }
    if (data) {
      applyLoadedSettings(data);
      const firstMod = firstEnabledModule(data.modules || {});
      if (firstMod && !modState.voice.enabled) {
        showModule(firstMod);
      }
    }
  } catch (err) {
    console.warn('loadSettings failed (running standalone or mock):', err);
  }
  syncAllUI();
}

export async function saveSettings(toastMsg?: string): Promise<void> {
  const sysIsland = Boolean($<HTMLInputElement>('#toggle-sys-island')?.checked);
  const voiceIsland = sysIsland && Boolean($<HTMLInputElement>('#toggle-island')?.checked);
  const payload: AuraSettingsPayload = {
    wake_word: $<HTMLSelectElement>('#sel-wakeword')?.value || 'nexus',
    voice_animations: Boolean($<HTMLInputElement>('#toggle-voice-anim')?.checked),
    island_animations: sysIsland,
    show_on_island: voiceIsland,
    launch_at_login: Boolean($<HTMLInputElement>('#toggle-startup')?.checked),
    auto_updater: Boolean($<HTMLInputElement>('#toggle-updater')?.checked),
    modules: structuredClone(modState),
    circle_search: { ...csState },
    companion: {
      voice_relay: true,
      touchpad: compState.touchpad,
      keyboard_relay: compState.keyboard_relay !== false,
      remote_terminal: Boolean(compState.remote_terminal),
      island_animation: compState.island_animation !== false,
      sensitivity: compState.sensitivity,
      paired_device: compState.paired_device || null,
      // Backend owns companion pairing secrets; never push stale/null tokens from UI.
      auth_token: null,
      pairing_code: null,
    },
  };

  try {
    const res = await invoke<boolean>('save_settings', { newSettings: payload });
    if (res === null) {
      await fetch('/api/settings', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      }).catch(() => {});
    }
    showToast(toastMsg || 'Settings saved');
    emit('settings:saved', { modules: payload.modules });
  } catch (err) {
    console.error('saveSettings failed:', err);
    showToast('Failed to save settings');
  }
}
