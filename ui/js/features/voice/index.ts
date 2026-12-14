import { $, $$, setText } from '../../core/dom.js';
import { on } from '../../core/bus.js';
import { invoke, listen } from '../../core/tauri.js';
import { showToast } from '../../core/toast.js';
import { cleanOptionLabel } from '../../core/navigation.js';
import { saveSettings } from '../../core/settings-store.js';

interface VoiceEventPayload {
  type?: string;
  status?: string;
  text?: string;
}

let vfClearTimer: ReturnType<typeof setTimeout> | undefined;
let currentMicMuted = false;
let currentMicDeviceName: string | null = null;

export function formatMicDeviceName(deviceName: string | null | undefined): string {
  const cleaned = typeof deviceName === 'string' ? deviceName.trim() : '';
  return cleaned || 'Default Windows microphone';
}

export function formatMicMutedLabel(muted: boolean): string {
  return muted ? 'Muted' : '';
}

function updateVoiceHudBanner(): void {
  const animOn = Boolean($<HTMLInputElement>('#toggle-voice-anim')?.checked);
  const sysIslandEl = $<HTMLInputElement>('#toggle-sys-island');
  const sysIslandOn = sysIslandEl ? sysIslandEl.checked : true;
  const islandOn = sysIslandOn && Boolean($<HTMLInputElement>('#toggle-island')?.checked);
  const pillEl = $('#voice-hud-pill');
  if (pillEl) {
    pillEl.classList.toggle('island', animOn && islandOn);
    pillEl.classList.toggle('muted', currentMicMuted);
  }
  const modeLabel = !animOn
    ? 'HUD Off'
    : islandOn
      ? 'Inex Island HUD'
      : 'Corner Pill';
  const statusWord = currentMicMuted ? 'Muted' : ($('#vf-status')?.textContent || 'Listening');
  setText('voice-hud-label', `${modeLabel} · ${statusWord}`);
}

function syncMicStatusDisplay(): void {
  const mutedEl = $('#voice-mic-sub');
  const mutedLabel = formatMicMutedLabel(currentMicMuted);
  if (mutedEl) {
    mutedEl.textContent = mutedLabel;
    mutedEl.hidden = !mutedLabel;
  }
  setText('voice-mic-device', formatMicDeviceName(currentMicDeviceName));
}

function applyMicMuteUI(isMuted: boolean): void {
  currentMicMuted = Boolean(isMuted);

  const btnHome = $('#btn-mute-home');
  if (btnHome) {
    btnHome.textContent = currentMicMuted ? 'Unmute Mic' : 'Mute Mic';
    btnHome.classList.toggle('btn-danger', currentMicMuted);
  }

  $('#vf-dot')?.classList.toggle('muted', currentMicMuted);

  const statusEl = $('#vf-status');
  if (statusEl) {
    statusEl.textContent = currentMicMuted ? 'Muted' : 'Listening';
    statusEl.classList.toggle('muted', currentMicMuted);
  }

  syncMicStatusDisplay();
  updateVoiceHudBanner();
}

async function refreshMicDeviceName(): Promise<void> {
  try {
    const dev = await invoke<string | null>('get_audio_input_name');
    if (typeof dev === 'string' && dev.trim()) {
      currentMicDeviceName = dev.trim();
      syncMicStatusDisplay();
    }
  } catch {
    /* ignore outside Tauri */
  }
}

async function toggleMicMute(): Promise<void> {
  try {
    const res = await invoke<boolean>('toggle_mic_mute');
    if (res !== null) applyMicMuteUI(res);
    else applyMicMuteUI(!currentMicMuted);
  } catch (err) {
    console.error('toggleMicMute failed:', err);
  }
}

function syncWakeSegment(): void {
  const sel = $<HTMLSelectElement>('#sel-wakeword');
  const val = sel?.value || 'hey google';
  $$<HTMLButtonElement>('#wake-seg-group .sg[data-wake]').forEach(btn => {
    btn.classList.toggle('on', btn.dataset.wake === val);
  });
}

function resetVoiceLog(): void {
  const vfStatus = $('#vf-status');
  const vfLog = $('#vf-log');
  if (vfStatus && !currentMicMuted) {
    vfStatus.textContent = 'Listening';
    vfStatus.classList.remove('muted');
  }
  if (vfLog) {
    const opt = $<HTMLSelectElement>('#sel-wakeword')?.selectedOptions?.[0];
    const label = opt ? cleanOptionLabel(opt) : 'Hey Google';
    vfLog.textContent = `Say "${label}" to begin...`;
    vfLog.classList.add('dim');
  }
  updateVoiceHudBanner();
}

function resetVoiceLogIfIdle(): void {
  const vfLog = $('#vf-log');
  if (vfClearTimer === undefined && vfLog && /^Say "/.test(vfLog.textContent || '')) {
    resetVoiceLog();
  }
}

function syncVoiceIslandRow(): void {
  const animOn = Boolean($<HTMLInputElement>('#toggle-voice-anim')?.checked);
  const sysIslandEl = $<HTMLInputElement>('#toggle-sys-island');
  const sysIslandOn = sysIslandEl ? sysIslandEl.checked : true;
  const togglePill = $<HTMLInputElement>('#toggle-voice-pill');
  const toggleIsland = $<HTMLInputElement>('#toggle-island');
  const rowPill = $('#row-voice-pill');
  const rowIsland = $('#row-voice-island');

  if (rowPill) rowPill.hidden = !animOn;
  if (rowIsland) rowIsland.hidden = !animOn;

  if (toggleIsland && togglePill) {
    if (!sysIslandOn) {
      toggleIsland.checked = false;
      togglePill.checked = true;
    } else {
      const islandMode = Boolean(toggleIsland.checked);
      togglePill.checked = !islandMode;
    }
  }
  updateVoiceHudBanner();
}

function cycleWakeWord(dir: number): void {
  const sel = $<HTMLSelectElement>('#sel-wakeword');
  if (!sel?.options?.length) return;
  const i = Math.max(0, sel.selectedIndex);
  const next = (i + dir + sel.options.length) % sel.options.length;
  sel.value = sel.options[next].value;
  sel.dispatchEvent(new Event('change'));
}

export interface IslandToggleDeps {
  isChecked: () => boolean;
  setChecked: (v: boolean) => void;
  setPillChecked?: (v: boolean) => void;
  isSystemIslandOn?: () => boolean;
  isAnimOn: () => boolean;
  checkInstalled: () => Promise<boolean>;
  syncCapsules: () => void;
  save: (toastMsg?: string) => Promise<void>;
  toast: (msg: string) => void;
}

export async function handleIslandToggleChange(deps: IslandToggleDeps): Promise<boolean> {
  const sysIslandOn = deps.isSystemIslandOn ? deps.isSystemIslandOn() : true;
  if (deps.isChecked()) {
    if (!sysIslandOn) {
      deps.setChecked(false);
      deps.setPillChecked?.(true);
      deps.syncCapsules();
      const msg = 'Enable Animation on Island in System settings first';
      await deps.save(msg);
      deps.toast(msg);
      return false;
    }
    let installed = false;
    try {
      installed = Boolean(await deps.checkInstalled());
    } catch {
      installed = false;
    }
    if (!installed) {
      deps.setChecked(false);
      deps.setPillChecked?.(true);
      deps.syncCapsules();
      const msg = deps.isAnimOn()
        ? 'Inex Island is not installed — using Corner Pill'
        : 'Inex Island is not installed';
      await deps.save(msg);
      deps.toast(msg);
      return false;
    }
    deps.setPillChecked?.(false);
    deps.syncCapsules();
    await deps.save('Inex Island connected');
    return true;
  }
  deps.setPillChecked?.(true);
  deps.syncCapsules();
  await deps.save('Voice Animation Pill enabled');
  return false;
}

export function initVoiceFeature(): void {
  const selWake = $<HTMLSelectElement>('#sel-wakeword');
  const toggleAnim = $<HTMLInputElement>('#toggle-voice-anim');
  const togglePill = $<HTMLInputElement>('#toggle-voice-pill');
  const toggleIsland = $<HTMLInputElement>('#toggle-island');
  const toggleSysIsland = $<HTMLInputElement>('#toggle-sys-island');

  $$<HTMLButtonElement>('#wake-seg-group .sg[data-wake]').forEach(btn => {
    btn.addEventListener('click', () => {
      if (!selWake || !btn.dataset.wake || selWake.value === btn.dataset.wake) return;
      selWake.value = btn.dataset.wake;
      selWake.dispatchEvent(new Event('change'));
    });
  });

  document.addEventListener('keydown', e => {
    if ($('#page-voice')?.classList.contains('on')) {
      if (e.key === 'ArrowLeft') cycleWakeWord(-1);
      if (e.key === 'ArrowRight') cycleWakeWord(1);
    }
  });

  selWake?.addEventListener('change', () => {
    syncWakeSegment();
    resetVoiceLogIfIdle();
    void saveSettings();
  });

  toggleAnim?.addEventListener('change', () => {
    syncVoiceIslandRow();
    void saveSettings(`Voice animations ${toggleAnim.checked ? 'on' : 'off'}`);
  });

  const runIslandSwitch = (wantIsland: boolean): void => {
    if (!toggleIsland) return;
    toggleIsland.checked = wantIsland;
    void handleIslandToggleChange({
      isChecked: () => Boolean(toggleIsland.checked),
      setChecked: v => {
        toggleIsland.checked = v;
      },
      setPillChecked: v => {
        if (togglePill) togglePill.checked = v;
      },
      isSystemIslandOn: () => (toggleSysIsland ? toggleSysIsland.checked : true),
      isAnimOn: () => Boolean(toggleAnim?.checked),
      checkInstalled: async () => Boolean(await invoke<boolean>('check_inex_island_installed')),
      syncCapsules: syncVoiceIslandRow,
      save: msg => saveSettings(msg),
      toast: showToast,
    });
  };

  togglePill?.addEventListener('change', () => {
    runIslandSwitch(!togglePill.checked);
  });

  toggleIsland?.addEventListener('change', () => {
    runIslandSwitch(Boolean(toggleIsland.checked));
  });

  $('#btn-mute-home')?.addEventListener('click', () => {
    void toggleMicMute();
  });

  $('#vf-clear')?.addEventListener('click', () => {
    if (vfClearTimer !== undefined) {
      clearTimeout(vfClearTimer);
      vfClearTimer = undefined;
    }
    resetVoiceLog();
  });

  on('settings:sync', () => {
    syncWakeSegment();
    syncVoiceIslandRow();
    resetVoiceLogIfIdle();
    void refreshMicDeviceName();
  });

  on('module:changed', ({ module }) => {
    if (module === 'voice') void refreshMicDeviceName();
  });

  void listen<VoiceEventPayload>('voice-event', ev => {
    const payload = ev?.payload;
    if (!payload) return;
    const vfStatus = $('#vf-status');
    const vfLog = $('#vf-log');
    if (vfStatus && payload.status && !currentMicMuted) {
      vfStatus.textContent = payload.status;
      vfStatus.classList.remove('muted');
    }
    if (vfLog && payload.text) {
      vfLog.textContent = payload.text;
      vfLog.classList.toggle('dim', !(payload.type === 'action' || payload.type === 'wake'));
    }
    updateVoiceHudBanner();

    if (vfClearTimer !== undefined) {
      clearTimeout(vfClearTimer);
      vfClearTimer = undefined;
    }
    if (payload.type === 'action') {
      vfClearTimer = setTimeout(() => {
        vfClearTimer = undefined;
        resetVoiceLog();
      }, 4200);
    }
  });

  void listen<{ muted?: boolean }>('mic-mute-changed', ev => {
    if (typeof ev?.payload?.muted === 'boolean') applyMicMuteUI(ev.payload.muted);
  });

  invoke<boolean>('get_mic_mute')
    .then(val => {
      if (typeof val === 'boolean') applyMicMuteUI(val);
    })
    .catch(() => {});

  void refreshMicDeviceName();
  syncMicStatusDisplay();
  syncWakeSegment();
  syncVoiceIslandRow();
}
