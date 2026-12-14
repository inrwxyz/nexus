import { $, setText } from '../../core/dom.js';
import { on } from '../../core/bus.js';
import { invoke, listen } from '../../core/tauri.js';
import { compState, navState } from '../../core/state.js';
import { showToast } from '../../core/toast.js';
import { saveSettings } from '../../core/settings-store.js';

export interface ShareInfo {
  save_dir: string;
  port: number;
  phone_port: number;
  active: boolean;
}

export interface ShareEventPayload {
  kind: 'start' | 'progress' | 'done' | 'fail';
  dir: 'rx' | 'tx';
  device?: string;
  name?: string;
  count?: number;
  pct?: number;
  mbps?: number;
  size_bytes?: number;
  saved_path?: string;
  message?: string;
}

let hideProgressTimer: ReturnType<typeof setTimeout> | undefined;

export function syncShareUi(): void {
  const btnPick = $<HTMLButtonElement>('#btn-share-pick');
  const sub = $('#comp-share-sub');
  const savePathEl = $('#share-save-path');
  const paired = Boolean(compState.paired);

  if (btnPick) btnPick.disabled = !paired;
  if (sub) {
    sub.textContent = paired
      ? `Drop files here or click Send Files · Encrypted LAN stream to ${compState.paired_device || 'phone'}`
      : 'Pair a phone above to send files directly over local Wi-Fi';
  }
  if (savePathEl) {
    savePathEl.textContent = compState.share_save_dir || 'Downloads\\Nexus Share';
  }
}

async function refreshShareInfo(): Promise<void> {
  try {
    const info = await invoke<ShareInfo>('nexus_share_get_info');
    if (info?.save_dir) {
      compState.share_save_dir = info.save_dir;
      syncShareUi();
    }
  } catch {
    /* ignore when offline outside Tauri */
  }
}

async function sendSelectedPaths(paths: string[]): Promise<void> {
  if (!paths.length) return;
  if (!compState.paired) {
    showToast('Pair a phone first to send files');
    return;
  }
  const btnPick = $<HTMLButtonElement>('#btn-share-pick');
  if (btnPick) btnPick.disabled = true;
  try {
    await invoke('nexus_share_send_files', { paths });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err || 'Transfer failed');
    showToast(msg);
  } finally {
    syncShareUi();
  }
}

function handleShareEvent(ev: ShareEventPayload): void {
  const row = $('#row-share-transfer');
  const title = $('#share-xfer-title');
  const meta = $('#share-xfer-meta');
  const fill = $<HTMLElement>('#share-xfer-fill');
  if (!row || !title || !meta || !fill) return;

  clearTimeout(hideProgressTimer);
  const labelPrefix = ev.dir === 'rx' ? 'Receiving' : 'Sending';

  if (ev.kind === 'start') {
    row.hidden = false;
    title.textContent = `${labelPrefix}: ${ev.name || 'Files'}`;
    meta.textContent = '0%';
    fill.style.width = '4%';
    return;
  }

  if (ev.kind === 'progress') {
    const pct = Math.max(0, Math.min(100, Math.round(ev.pct || 0)));
    const mbps = Number(ev.mbps || 0);
    row.hidden = false;
    title.textContent = `${labelPrefix}: ${ev.name || 'File'}`;
    meta.textContent = mbps > 0 ? `${pct}% · ${mbps.toFixed(1)} MB/s` : `${pct}%`;
    fill.style.width = `${pct}%`;
    return;
  }

  if (ev.kind === 'done') {
    row.hidden = false;
    fill.style.width = '100%';
    const doneLabel = ev.dir === 'rx' ? 'Saved' : 'Sent';
    title.textContent = `${doneLabel}: ${ev.name || 'Files'}`;
    meta.textContent = ev.mbps && ev.mbps > 0 ? `100% · ${ev.mbps.toFixed(1)} MB/s` : '100%';
    showToast(ev.dir === 'rx' ? `Received ${ev.name || 'files'}` : `Sent ${ev.name || 'files'}`);
    hideProgressTimer = setTimeout(() => {
      row.hidden = true;
    }, 3200);
    return;
  }

  if (ev.kind === 'fail') {
    row.hidden = true;
    fill.style.width = '0%';
    if (ev.message) showToast(ev.message);
  }
}

export function initCompanionShare(): void {
  const dropzone = $('#comp-share-dropzone');
  const btnPick = $<HTMLButtonElement>('#btn-share-pick');
  const btnOpenDir = $('#btn-share-open-dir');
  const btnChangeDir = $('#btn-share-change-dir');

  btnPick?.addEventListener('click', async () => {
    try {
      const picked = await invoke<string[]>('nexus_share_pick_files');
      if (Array.isArray(picked) && picked.length > 0) {
        await sendSelectedPaths(picked);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || 'Could not pick files');
      showToast(msg);
    }
  });

  btnOpenDir?.addEventListener('click', () => {
    void invoke('nexus_share_open_save_dir');
  });

  btnChangeDir?.addEventListener('click', async () => {
    try {
      const dir = await invoke<string | null>('nexus_share_choose_save_dir');
      if (dir) {
        compState.share_save_dir = dir;
        setText('share-save-path', dir);
        await saveSettings('Save folder updated');
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || 'Could not change folder');
      showToast(msg);
    }
  });

  // Prevent browser navigation on file drag; native file paths arrive via tauri://drag-drop.
  dropzone?.addEventListener('dragover', ev => ev.preventDefault());
  dropzone?.addEventListener('drop', ev => ev.preventDefault());

  void listen<{ paths?: string[] }>('tauri://drag-enter', () => {
    if (navState.curModule === 'companion' && compState.paired) {
      dropzone?.classList.add('is-drag');
    }
  });
  void listen('tauri://drag-leave', () => {
    dropzone?.classList.remove('is-drag');
  });
  void listen<{ paths?: string[] }>('tauri://drag-drop', ev => {
    dropzone?.classList.remove('is-drag');
    if (navState.curModule !== 'companion') return;
    const paths = ev?.payload?.paths;
    if (Array.isArray(paths) && paths.length > 0) {
      void sendSelectedPaths(paths);
    }
  });

  void listen<ShareEventPayload>('nexus-share-event', ev => {
    if (ev?.payload) handleShareEvent(ev.payload);
  });

  on('companion:pairing-changed', syncShareUi);
  on('settings:sync', syncShareUi);

  void refreshShareInfo();
  syncShareUi();
}
