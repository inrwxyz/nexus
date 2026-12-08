import { describe, expect, it, vi } from 'vitest';
import { handleIslandToggleChange } from '../ui/js/features/voice/index.js';

describe('Dynamic Notch single-check toggle behavior', () => {
  it('stays connected when Dynamic Notch is installed on toggle ON', async () => {
    let checked = true;
    const saved: Array<string | undefined> = [];
    const syncCapsules = vi.fn();
    const checkInstalled = vi.fn().mockResolvedValue(true);

    const connected = await handleIslandToggleChange({
      isChecked: () => checked,
      setChecked: v => {
        checked = v;
      },
      isAnimOn: () => true,
      checkInstalled,
      syncCapsules,
      save: async msg => {
        saved.push(msg);
      },
      toast: vi.fn(),
    });

    expect(connected).toBe(true);
    expect(checked).toBe(true);
    expect(checkInstalled).toHaveBeenCalledTimes(1);
    expect(syncCapsules).toHaveBeenCalledTimes(1);
    expect(saved).toEqual(['Dynamic Notch connected']);
  });

  it('turns back off and falls back to Corner Pill when Dynamic Notch is missing', async () => {
    let checked = true;
    const saved: Array<string | undefined> = [];
    const toasts: string[] = [];
    const syncCapsules = vi.fn();
    const checkInstalled = vi.fn().mockResolvedValue(false);

    const connected = await handleIslandToggleChange({
      isChecked: () => checked,
      setChecked: v => {
        checked = v;
      },
      isAnimOn: () => true,
      checkInstalled,
      syncCapsules,
      save: async msg => {
        saved.push(msg);
      },
      toast: msg => {
        toasts.push(msg);
      },
    });

    expect(connected).toBe(false);
    expect(checked).toBe(false);
    expect(checkInstalled).toHaveBeenCalledTimes(1);
    expect(syncCapsules).toHaveBeenCalledTimes(1);
    expect(toasts).toEqual(['Dynamic Notch is not installed — using Corner Pill']);
    expect(saved).toEqual(['Dynamic Notch is not installed — using Corner Pill']);
  });

  it('does not check installation when turning Dynamic Notch OFF', async () => {
    let checked = false;
    const checkInstalled = vi.fn();
    const saved: Array<string | undefined> = [];

    const connected = await handleIslandToggleChange({
      isChecked: () => checked,
      setChecked: v => {
        checked = v;
      },
      isAnimOn: () => true,
      checkInstalled,
      syncCapsules: vi.fn(),
      save: async msg => {
        saved.push(msg);
      },
      toast: vi.fn(),
    });

    expect(connected).toBe(false);
    expect(checkInstalled).not.toHaveBeenCalled();
    expect(saved).toEqual(['Dynamic Notch display off']);
  });
});
