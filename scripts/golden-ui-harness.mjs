import { createServer } from 'node:http';
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { extname, join, resolve } from 'node:path';
import { chromium } from 'playwright-core';
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';

const rootDir = resolve(import.meta.dirname, '..');
const captureMode = process.argv.includes('--capture');
const targetSubdir = process.argv.includes('--dist') ? 'dist' : 'ui';
const serveRoot = join(rootDir, targetSubdir);
const goldenDir = join(rootDir, 'test-output', 'golden');
const currentDir = join(rootDir, 'test-output', 'current');
const diffDir = join(rootDir, 'test-output', 'diff');

mkdirSync(goldenDir, { recursive: true });
mkdirSync(currentDir, { recursive: true });
mkdirSync(diffDir, { recursive: true });

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.svg': 'image/svg+xml',
};

function startStaticServer(dir) {
  return new Promise(resolveSrv => {
    const srv = createServer((req, res) => {
      const urlPath = (req.url || '/').split('?')[0];
      const safeRel = urlPath === '/' ? 'settings.html' : urlPath.replace(/^\/+/, '');
      const filePath = join(dir, safeRel);
      if (!filePath.startsWith(dir) || !existsSync(filePath) || statSync(filePath).isDirectory()) {
        res.writeHead(404);
        res.end('Not found');
        return;
      }
      const ext = extname(filePath).toLowerCase();
      res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
      res.end(readFileSync(filePath));
    });
    srv.listen(0, '127.0.0.1', () => {
      const addr = srv.address();
      resolveSrv({ srv, baseUrl: `http://127.0.0.1:${addr.port}` });
    });
  });
}

function findEdge() {
  const candidates = [
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  ];
  for (const c of candidates) {
    if (existsSync(c)) return c;
  }
  throw new Error('Microsoft Edge not found on this machine.');
}

function installTauriMock() {
  return () => {
    let settingsState = {
      wake_word: 'nexus',
      voice_animations: true,
      island_animations: true,
      show_on_island: false,
      launch_at_login: false,
      auto_updater: true,
      modules: {
        voice: { enabled: true },
        search: { enabled: true },
        companion: { enabled: true },
        scrcpy: { enabled: true },
      },
      circle_search: {
        on_screen_trigger: false,
        hotkey: 'Ctrl+Shift+S',
        default_action: 'ask',
        target_lang: 'bn',
        translate_mode: 'in_place',
      },
      companion: {
        voice_relay: true,
        touchpad: true,
        keyboard_relay: true,
        remote_terminal: false,
        island_animation: true,
        sensitivity: 1.2,
        paired_device: 'RMX5070',
        auth_token: 'mock-token-123456',
        pairing_code: null,
      },
    };

    window.__TAURI__ = {
      core: {
        invoke: async (cmd, args) => {
          switch (cmd) {
            case 'get_settings':
              return settingsState;
            case 'save_settings':
              if (args?.newSettings) settingsState = args.newSettings;
              return true;
            case 'get_mic_mute':
              return false;
            case 'get_audio_input_name':
              return 'Microphone (Studio Audio)';
            case 'get_app_version':
              return '2.0.8';
            case 'toggle_mic_mute':
              return true;
            case 'get_circle_search_status':
              return { enabled: true, on_screen_trigger: false, hotkey: 'Ctrl+Shift+S' };
            case 'get_companion_pairing_info':
              return { paired: false, device: null };
            case 'generate_companion_qr':
              return {
                paired: false,
                qr_svg: '<svg viewBox="0 0 29 29" xmlns="http://www.w3.org/2000/svg"><rect width="29" height="29" fill="#ffffff"/><rect x="4" y="4" width="7" height="7" fill="#000000"/><rect x="18" y="4" width="7" height="7" fill="#000000"/><rect x="4" y="18" width="7" height="7" fill="#000000"/></svg>',
              };
            case 'sc_load_prefs':
              return { res: '1080', bitrate: '8', fps: '60', audioBuf: '120', audioCodec: 'auto' };
            case 'sc_devices':
              return [{ serial: '192.168.1.10:5555', state: 'device', model: 'RMX5070', is_wireless: true }];
            case 'sc_active':
              return false;
            default:
              return null;
          }
        },
      },
      event: { listen: async () => () => {} },
      window: {
        getCurrentWindow: () => ({
          isMaximized: async () => false,
          minimize: async () => {},
          maximize: async () => {},
          unmaximize: async () => {},
          onResized: async () => () => {},
        }),
      },
    };
  };
}

function comparePng(name, buf, maxDiffRatio = 0.002) {
  const curPath = join(currentDir, name);
  const goldPath = join(goldenDir, name);
  writeFileSync(curPath, buf);

  if (captureMode || !existsSync(goldPath)) {
    writeFileSync(goldPath, buf);
    return { name, mode: 'captured', diffPixels: 0, ratio: 0 };
  }

  const a = PNG.sync.read(readFileSync(goldPath));
  const b = PNG.sync.read(buf);
  if (a.width !== b.width || a.height !== b.height) {
    throw new Error(`Dimension mismatch for ${name}: golden=${a.width}x${a.height}, current=${b.width}x${b.height}`);
  }
  const diff = new PNG({ width: a.width, height: a.height });
  const diffPixels = pixelmatch(a.data, b.data, diff.data, a.width, a.height, { threshold: 0.1 });
  const ratio = diffPixels / (a.width * a.height);
  if (ratio > maxDiffRatio) {
    writeFileSync(join(diffDir, name), PNG.sync.write(diff));
  }
  return { name, mode: 'compared', diffPixels, ratio, pass: ratio <= maxDiffRatio };
}

async function run() {
  const { srv, baseUrl } = await startStaticServer(serveRoot);
  const browser = await chromium.launch({
    executablePath: findEdge(),
    headless: true,
    args: ['--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage'],
  });

  const errors = [];
  const results = [];

  try {
    const ctx = await browser.newContext({ viewport: { width: 1100, height: 720 }, deviceScaleFactor: 1 });
    const page = await ctx.newPage();
    page.on('pageerror', e => errors.push(`pageerror: ${e.message}`));
    await page.addInitScript(installTauriMock());
    await page.goto(`${baseUrl}/settings.html`, { waitUntil: 'domcontentloaded' });
    await page.waitForTimeout(350);

    // 1. Verify clean flat 7-item sidebar (no group headers, no status dots) + clean Voice mic UI
    const navCheck = await page.evaluate(() => {
      const groupHeaders = document.querySelectorAll('#modules .gl').length;
      const dotIndicators = document.querySelectorAll('#modules .dot-ind').length;
      const items = Array.from(document.querySelectorAll('#modules .nv')).map(el => {
        const r = el.getBoundingClientRect();
        return { nav: el.getAttribute('data-nav'), w: Math.round(r.width), h: Math.round(r.height) };
      });
      const uniform = items.length === 7 && items.every(b => b.w === items[0].w && b.h === items[0].h);
      const micDevice = document.getElementById('voice-mic-device')?.textContent || '';
      const micSubHidden = Boolean(document.getElementById('voice-mic-sub')?.hidden);
      const hasVoiceMicBadge = Boolean(document.getElementById('voice-mic-badge'));
      const hasSecondMuteBtn = Boolean(document.getElementById('btn-toggle-mic-voice'));
      const hasVoiceReplyToggle = Boolean(document.getElementById('toggle-voice-reply'));
      const hasVoiceGenderGroup = Boolean(document.getElementById('voice-gender-group'));
      const hasVoiceTestBtn = Boolean(document.getElementById('btn-voice-test'));
      const wakeKeys = Array.from(document.querySelectorAll('#wake-seg-group .sg')).map(el =>
        (el.getAttribute('data-wake') || '').toLowerCase()
      );
      return {
        groupHeaders,
        dotIndicators,
        uniform,
        items,
        micDevice,
        micSubHidden,
        hasVoiceMicBadge,
        hasSecondMuteBtn,
        hasVoiceReplyToggle,
        hasVoiceGenderGroup,
        hasVoiceTestBtn,
        wakeKeys,
      };
    });
    if (navCheck.groupHeaders !== 0) {
      throw new Error(`Expected flat sidebar with 0 group headers, got ${navCheck.groupHeaders}`);
    }
    if (navCheck.dotIndicators !== 0) {
      throw new Error(`Expected 0 sidebar dots, got ${navCheck.dotIndicators}`);
    }
    if (!navCheck.uniform) {
      throw new Error(`Expected 7 uniform sidebar items, got ${JSON.stringify(navCheck.items)}`);
    }
    if (navCheck.micDevice !== 'Microphone (Studio Audio)') {
      throw new Error(`Expected detected mic name, got "${navCheck.micDevice}"`);
    }
    if (!navCheck.micSubHidden || navCheck.hasVoiceMicBadge || navCheck.hasSecondMuteBtn) {
      throw new Error(`Unexpected redundant mic status controls: ${JSON.stringify(navCheck)}`);
    }
    if (navCheck.hasVoiceReplyToggle || navCheck.hasVoiceGenderGroup || navCheck.hasVoiceTestBtn) {
      throw new Error(`Removed spoken reply controls still present in Voice page: ${JSON.stringify(navCheck)}`);
    }
    if (navCheck.wakeKeys.join(',') !== 'nexus,jarvis,nova') {
      throw new Error(`Expected wake options [nexus, jarvis, nova], got ${JSON.stringify(navCheck.wakeKeys)}`);
    }
    results.push(comparePng('01_voice.png', await page.screenshot()));

    // 2. Commands
    await page.click('.nv[data-nav="commands"]');
    await page.waitForTimeout(200);
    results.push(comparePng('02_commands.png', await page.screenshot()));

    // 3. Circle to Search (clickable banner, no standalone Launch Now button)
    await page.click('.nv[data-nav="search"]');
    await page.waitForTimeout(200);
    const hasClickableCard = (await page.locator('#btn-cs-launch.pv-launch').count()) === 1;
    if (!hasClickableCard) throw new Error('Expected clickable #btn-cs-launch preview card');
    results.push(comparePng('03_circle_search.png', await page.screenshot()));

    // 4. Phone Link (QR stays idle until Generate QR is clicked; no Connected text or redundant Enable Phone Link row)
    await page.click('.nv[data-nav="companion"]');
    await page.waitForTimeout(250);
    const companionCheck = await page.evaluate(() => {
      const qrIdleVisible = document.getElementById('comp-qr-idle')?.offsetParent !== null;
      const qrActiveEl = document.getElementById('comp-qr-active');
      const qrActiveHidden = Boolean(qrActiveEl?.hidden);
      const pairedText = document.getElementById('row-comp-paired')?.textContent || '';
      const hasEnablePhoneLinkRow = Array.from(document.querySelectorAll('#page-companion .t')).some(
        el => el.textContent?.trim() === 'Enable Phone Link'
      );
      const hasKeyboardRelay = Boolean(document.getElementById('toggle-comp-keyboard'));
      const hasCompIsland = Boolean(document.getElementById('toggle-comp-island'));
      const hasRemovedShareZone = Boolean(document.getElementById('comp-share-dropzone')) || Boolean(document.getElementById('btn-share-pick'));
      return {
        qrIdleVisible,
        qrActiveHidden,
        hasConnectedText: /\bConnected\b/i.test(pairedText),
        hasEnablePhoneLinkRow,
        hasKeyboardRelay,
        hasCompIsland,
        hasRemovedShareZone,
      };
    });
    if (!companionCheck.qrIdleVisible || !companionCheck.qrActiveHidden) {
      throw new Error('Expected Phone Link QR to stay hidden until Generate QR is clicked');
    }
    if (companionCheck.hasConnectedText) {
      throw new Error('Unexpected "Connected" text still present in Phone Link paired row');
    }
    if (companionCheck.hasEnablePhoneLinkRow) {
      throw new Error('Removed Phone Link toggle row should not be present');
    }
    if (!companionCheck.hasKeyboardRelay || !companionCheck.hasCompIsland) {
      throw new Error('Expected Keyboard Relay and Animation on Island toggles inside Phone Link');
    }
    if (companionCheck.hasRemovedShareZone) {
      throw new Error('Removed Nexus Share card should not be present inside Phone Link page');
    }
    results.push(comparePng('04_phone_link.png', await page.screenshot()));

    await page.click('#btn-comp-gen-qr');
    await page.waitForTimeout(150);
    const qrBoundsOk = await page.evaluate(() => {
      const box = document.querySelector('#comp-qr')?.getBoundingClientRect();
      const svg = document.querySelector('#comp-qr svg')?.getBoundingClientRect();
      if (!box || !svg || svg.width <= 0 || svg.height <= 0) return false;
      return (
        svg.left >= box.left + 8 &&
        svg.top >= box.top + 8 &&
        svg.right <= box.right - 8 &&
        svg.bottom <= box.bottom - 8
      );
    });
    if (!qrBoundsOk) throw new Error('Generated QR SVG clipped or missing padding inside #comp-qr');
    await page.click('#btn-comp-hide-qr');

    // 5. Screen Mirror
    await page.click('.nv[data-nav="scrcpy"]');
    await page.waitForTimeout(250);
    results.push(comparePng('05_screen_mirror.png', await page.screenshot()));

    // 6. System (verify Active Modules switch + divider ::before rules exist)
    await page.click('.nv[data-nav="system"]');
    await page.waitForTimeout(200);
    const sysCheck = await page.evaluate(() => {
      const slots = Array.from(document.querySelectorAll('#sys-modules-card .mod-sys-slot'));
      const secondDivider = slots[1] ? getComputedStyle(slots[1], '::before').content : '';
      const hasCompanionSwitch = Boolean(document.querySelector('#sys-companion input[data-mod-enabled="companion"]'));
      return { slotCount: slots.length, secondDivider, hasCompanionSwitch };
    });
    if (sysCheck.slotCount !== 4 || !sysCheck.hasCompanionSwitch || sysCheck.secondDivider === 'none') {
      throw new Error(`System Active Modules structure check failed: ${JSON.stringify(sysCheck)}`);
    }
    results.push(comparePng('06_system.png', await page.screenshot()));

    // 7. About (verify top Developer row + avatar loaded, no Companion APK Verified or How Nexus Works)
    await page.click('.nv[data-nav="about"]');
    await page.waitForTimeout(250);
    const aboutCheck = await page.evaluate(() => {
      const img = document.getElementById('inex-dev-avatar');
      const loaded = img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0;
      const aboutText = document.getElementById('page-about')?.textContent || '';
      return {
        loaded,
        hasCompanionVerified: aboutText.includes('Companion APK Status'),
        hasHowNexusWorks: aboutText.includes('How Nexus Works'),
      };
    });
    if (!aboutCheck.loaded) throw new Error('Expected Inexorion avatar image to load cleanly');
    if (aboutCheck.hasCompanionVerified || aboutCheck.hasHowNexusWorks) {
      throw new Error(`Removed sections still present on About: ${JSON.stringify(aboutCheck)}`);
    }
    results.push(comparePng('07_about.png', await page.screenshot()));

    // 8. Light theme verification
    await page.click('.nv[data-nav="system"]');
    await page.click('.theme-opt[data-theme-opt="light"]');
    await page.waitForTimeout(450);
    results.push(comparePng('08_system_light.png', await page.screenshot()));

    if (captureMode) {
      console.log(`Captured ${results.length} views from ${targetSubdir}/ -> ${goldenDir}`);
    } else {
      console.log('\n=== NEXUS GOLDEN IMAGE COMPARISON ===');
      let failed = 0;
      for (const r of results) {
        const pct = (r.ratio * 100).toFixed(3);
        const flag = r.pass ? 'PASS' : 'FAIL';
        console.log(`  ${flag}  ${r.name}: diff=${r.diffPixels} px (${pct}%)`);
        if (!r.pass) failed++;
      }
      if (failed > 0 || errors.length > 0) {
        if (errors.length) console.error('Errors:', errors);
        process.exitCode = 1;
      }
    }
  } finally {
    await browser.close();
    srv.close();
  }
}

run().catch(err => {
  console.error(err);
  process.exit(1);
});
