import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const root = resolve(import.meta.dirname, '..');

describe('Voice, Phone Link & System UI layout guarantees', () => {
  it('removes Nexus Share and third-party wake/voice labels cleanly while exposing spoken reply controls', () => {
    const html = readFileSync(resolve(root, 'ui/settings.html'), 'utf8');
    const compStart = html.indexOf('<section id="page-companion"');
    const compEnd = html.indexOf('<section id="page-scrcpy"');
    const compSection = html.slice(compStart, compEnd);

    expect(compSection).not.toContain('Connected</small>');
    expect(compSection).not.toContain('Enable Phone Link');
    expect(compSection).not.toContain('Nexus Share');
    expect(compSection).not.toContain('id="comp-share-dropzone"');
    expect(compSection).not.toContain('id="btn-share-pick"');
    expect(compSection).toContain('id="toggle-comp-keyboard"');
    expect(compSection).toContain('id="toggle-comp-island"');
    expect(compSection).toContain('id="comp-device-dot"');

    const voiceStart = html.indexOf('<section id="page-voice"');
    const voiceEnd = html.indexOf('<section id="page-commands"');
    const voiceSection = html.slice(voiceStart, voiceEnd);
    expect(voiceSection).toContain('data-wake="nexus"');
    expect(voiceSection).toContain('data-wake="jarvis"');
    expect(voiceSection).toContain('data-wake="nova"');
    expect(voiceSection).not.toContain('hey google');
    expect(voiceSection).not.toContain('alexa');
    expect(voiceSection).not.toContain('id="toggle-voice-reply"');
    expect(voiceSection).not.toContain('id="voice-gender-group"');
    expect(voiceSection).not.toContain('id="btn-voice-test"');
    expect(voiceSection).not.toContain('Woman');
    expect(voiceSection).not.toContain('Girl');
    expect(voiceSection).not.toContain('Boy');
    expect(voiceSection).toContain('id="toggle-voice-pill"');
    expect(voiceSection).toContain('id="toggle-island"');

    const sysStart = html.indexOf('<section id="page-system"');
    const sysEnd = html.indexOf('<section id="page-about"');
    const sysSection = html.slice(sysStart, sysEnd);
    expect(sysSection).toContain('id="toggle-sys-island"');
  });

  it('adds horizontal dividers between Active Modules slots without CSS !important', () => {
    const css = readFileSync(resolve(root, 'styles-parts/03-controls-and-sheets.css'), 'utf8');
    expect(css).toContain('.mod-sys-slot + .mod-sys-slot::before');
    expect(css).not.toContain('!important');
  });
});
