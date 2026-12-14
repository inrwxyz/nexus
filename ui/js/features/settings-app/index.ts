import { $, $$, setText } from '../../core/dom.js';
import { invoke, listen } from '../../core/tauri.js';
import { resetUiStateToDefaults } from '../../core/state.js';
import { applyTheme } from '../../core/theme.js';
import { showToast } from '../../core/toast.js';
import { saveSettings, syncAllUI } from '../../core/settings-store.js';

interface UpdateCheckResult {
  available: boolean;
  current_version: string;
  latest_version: string;
  error?: string | null;
}

const SUB_DEFAULT = 'GitHub Releases';
let resetArmed = false;
let resetTimer: ReturnType<typeof setTimeout> | undefined;
let checking = false;
let updateReadyVersion: string | null = null;

function initResetControl(): void {
  const row = $('#btn-reset-app');
  const label = $('#reset-label');
  const sub = $('#reset-sub');
  if (!row) return;

  function disarm(): void {
    resetArmed = false;
    row?.classList.remove('confirm');
    if (label) label.textContent = 'Reset App';
    if (sub) {
      sub.textContent = '';
      sub.hidden = true;
    }
    if (resetTimer !== undefined) {
      clearTimeout(resetTimer);
      resetTimer = undefined;
    }
  }

  row.addEventListener('click', async () => {
    if (!resetArmed) {
      resetArmed = true;
      row.classList.add('confirm');
      if (label) label.textContent = 'Click again to confirm';
      if (sub) {
        sub.textContent = 'This cannot be undone.';
        sub.hidden = false;
      }
      if (resetTimer !== undefined) clearTimeout(resetTimer);
      resetTimer = setTimeout(disarm, 4000);
      return;
    }

    disarm();
    resetUiStateToDefaults();

    const selWake = $<HTMLSelectElement>('#sel-wakeword');
    const tAnim = $<HTMLInputElement>('#toggle-voice-anim');
    const tPill = $<HTMLInputElement>('#toggle-voice-pill');
    const tSysIsland = $<HTMLInputElement>('#toggle-sys-island');
    const tIsland = $<HTMLInputElement>('#toggle-island');
    const tStartup = $<HTMLInputElement>('#toggle-startup');
    const tUpdater = $<HTMLInputElement>('#toggle-updater');

    if (selWake) selWake.value = 'hey google';
    if (tAnim) tAnim.checked = true;
    if (tSysIsland) tSysIsland.checked = true;
    if (tPill) tPill.checked = true;
    if (tIsland) tIsland.checked = false;
    if (tStartup) tStartup.checked = false;
    if (tUpdater) tUpdater.checked = true;

    applyTheme();
    syncAllUI();
    await saveSettings('App reset to defaults');
  });
}

function initUpdaterControl(): void {
  const btn = $<HTMLButtonElement>('#btn-check-update');
  const sub = $('#about-update-sub');
  if (!btn) return;

  const resetBanner = (ms = 3500): ReturnType<typeof setTimeout> =>
    setTimeout(() => {
      if (updateReadyVersion) return;
      btn.classList.remove('btn-primary');
      btn.textContent = 'Check for updates';
      if (sub) sub.textContent = SUB_DEFAULT;
    }, ms);

  function markUpdateAvailable(ver: string): void {
    updateReadyVersion = ver;
    checking = false;
    btn?.classList.add('btn-primary');
    if (btn) btn.textContent = `Install v${ver}`;
    if (sub) sub.textContent = 'Update ready — click to download & restart';
  }

  btn.addEventListener('click', async () => {
    if (checking) return;

    if (updateReadyVersion) {
      checking = true;
      btn.textContent = `Downloading v${updateReadyVersion}...`;
      if (sub) sub.textContent = 'App will restart after installation';
      try {
        await invoke('apply_update');
      } catch (err) {
        btn.textContent = 'Update failed';
        if (sub) sub.textContent = String(err || 'Error applying update');
        updateReadyVersion = null;
        resetBanner(4000);
      } finally {
        checking = false;
      }
      return;
    }

    checking = true;
    btn.textContent = 'Checking...';
    if (sub) sub.textContent = 'Contacting GitHub releases';

    try {
      const res = await invoke<UpdateCheckResult>('check_update');
      if (res?.available && res.latest_version) {
        markUpdateAvailable(res.latest_version);
      } else if (res) {
        btn.textContent = "You're up to date";
        if (sub) sub.textContent = res.error || `v${res.current_version || '2.0.7'} is the latest`;
        resetBanner();
      } else {
        btn.textContent = 'Check for updates';
        if (sub) sub.textContent = SUB_DEFAULT;
      }
    } catch (err) {
      btn.textContent = 'Check failed';
      if (sub) sub.textContent = String(err || 'Network error');
      resetBanner();
    } finally {
      checking = false;
    }
  });

  void listen<{ version?: string }>('update-available', ev => {
    if (ev?.payload?.version) markUpdateAvailable(ev.payload.version);
  });
}

async function syncAppVersionBadge(): Promise<void> {
  try {
    const ver = await invoke<string>('get_app_version');
    if (typeof ver === 'string' && ver.trim()) {
      const el = $('#about-ver-badge');
      if (el) el.innerHTML = `<i></i>v${ver.trim()}`;
      setText('about-ver-text', `v${ver.trim()}`);
    }
  } catch {
    /* keep static fallback outside Tauri */
  }
}

export function initSettingsAppFeature(): void {
  [$<HTMLInputElement>('#toggle-startup'), $<HTMLInputElement>('#toggle-updater')].forEach(el => {
    el?.addEventListener('change', () => {
      syncAllUI();
      void saveSettings();
    });
  });

  const tSysIsland = $<HTMLInputElement>('#toggle-sys-island');
  tSysIsland?.addEventListener('change', async () => {
    const tAnim = $<HTMLInputElement>('#toggle-voice-anim');
    const tPill = $<HTMLInputElement>('#toggle-voice-pill');
    const tVoiceIsland = $<HTMLInputElement>('#toggle-island');

    if (tSysIsland.checked) {
      let installed = false;
      try {
        installed = Boolean(await invoke<boolean>('check_inex_island_installed'));
      } catch {
        installed = false;
      }
      if (!installed) {
        tSysIsland.checked = false;
        if (tVoiceIsland) tVoiceIsland.checked = false;
        if (tPill) tPill.checked = true;
        showToast('Inex Island is not installed');
        syncAllUI();
        void saveSettings();
        return;
      }
      if (tAnim?.checked && tVoiceIsland && tPill) {
        tVoiceIsland.checked = true;
        tPill.checked = false;
      }
      syncAllUI();
      void saveSettings('Animation on Island enabled');
      return;
    }

    if (tVoiceIsland) tVoiceIsland.checked = false;
    if (tPill) tPill.checked = true;
    syncAllUI();
    void saveSettings('Animation on Island off');
  });

  $$<HTMLElement>('[data-external-url]').forEach(row => {
    row.addEventListener('click', () => {
      const url = row.dataset.externalUrl;
      if (url) void invoke('open_browser', { url });
    });
  });

  void syncAppVersionBadge();
  initResetControl();
  initUpdaterControl();
}
