import { describe, expect, it, vi } from 'vitest';
import {
  formatMicDeviceName,
  formatMicMutedLabel,
  handleIslandToggleChange,
} from '../ui/js/features/voice/index.js';

describe('Inex Island single-check toggle behavior', () => {
  it('stays connected when Inex Island is installed on toggle ON', async () => {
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
    expect(saved).toEqual(['Inex Island connected']);
  });

  it('turns back off and falls back to Corner Pill when Inex Island is missing', async () => {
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
    expect(toasts).toEqual(['Inex Island is not installed — using Corner Pill']);
    expect(saved).toEqual(['Inex Island is not installed — using Corner Pill']);
  });

  it('turns back off and falls back to Voice Animation Pill when System Animation on Island is off', async () => {
    let checked = true;
    let pillChecked = false;
    const saved: Array<string | undefined> = [];
    const toasts: string[] = [];
    const syncCapsules = vi.fn();
    const checkInstalled = vi.fn();

    const connected = await handleIslandToggleChange({
      isChecked: () => checked,
      setChecked: v => {
        checked = v;
      },
      setPillChecked: v => {
        pillChecked = v;
      },
      isSystemIslandOn: () => false,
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
    expect(pillChecked).toBe(true);
    expect(checkInstalled).not.toHaveBeenCalled();
    expect(toasts).toEqual(['Enable Animation on Island in System settings first']);
  });

  it('does not check installation when turning Inex Island OFF and enables Voice Animation Pill', async () => {
    let checked = false;
    let pillChecked = false;
    const checkInstalled = vi.fn();
    const saved: Array<string | undefined> = [];

    const connected = await handleIslandToggleChange({
      isChecked: () => checked,
      setChecked: v => {
        checked = v;
      },
      setPillChecked: v => {
        pillChecked = v;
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
    expect(pillChecked).toBe(true);
    expect(checkInstalled).not.toHaveBeenCalled();
    expect(saved).toEqual(['Voice Animation Pill enabled']);
  });
});

describe('Voice microphone label formatting', () => {
  it('displays detected device name cleanly and shows muted text only while muted', () => {
    expect(formatMicDeviceName('Microphone (Blue Yeti)')).toBe('Microphone (Blue Yeti)');
    expect(formatMicDeviceName('  ')).toBe('Default Windows microphone');
    expect(formatMicDeviceName(null)).toBe('Default Windows microphone');
    expect(formatMicMutedLabel(false)).toBe('');
    expect(formatMicMutedLabel(true)).toBe('Muted');
  });
});
