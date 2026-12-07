// RuPost Landing Page 单元测试与契约守护
// 基于 Node.js 原生 node --test，零 npm / node_modules 依赖

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '../..');
const websiteDir = path.join(repoRoot, 'website');

function createMockLandingDom(initialTheme = 'dark') {
  const elements = new Map();
  const tabButtons = {
    install: [],
    demo: [],
  };
  let docTheme = initialTheme;
  const storage = new Map();
  let copiedText = null;

  function makeEl(id, dataset = {}) {
    return {
      id,
      textContent: '',
      innerHTML: '',
      dataset,
      attributes: {},
      classList: {
        _set: new Set(),
        add(cls) {
          this._set.add(cls);
        },
        remove(cls) {
          this._set.delete(cls);
        },
        toggle(cls, force) {
          if (force === undefined) {
            if (this._set.has(cls)) this._set.delete(cls);
            else this._set.add(cls);
          } else if (force) {
            this._set.add(cls);
          } else {
            this._set.delete(cls);
          }
        },
        contains(cls) {
          return this._set.has(cls);
        },
      },
      setAttribute(k, v) {
        this.attributes[k] = String(v);
      },
      getAttribute(k) {
        return this.attributes[k] ?? null;
      },
    };
  }

  for (const method of ['curl', 'binstall', 'cargo']) {
    const btn = makeEl(`install-tab-${method}`, { installTab: method });
    tabButtons.install.push(btn);
  }
  for (const scene of ['living', 'drift', 'incident']) {
    const btn = makeEl(`demo-tab-${scene}`, { demoTab: scene });
    tabButtons.demo.push(btn);
  }

  const mockDocument = {
    documentElement: {
      getAttribute(k) {
        return k === 'data-theme' ? docTheme : null;
      },
      setAttribute(k, v) {
        if (k === 'data-theme') docTheme = String(v);
      },
    },
    getElementById(id) {
      if (!elements.has(id)) {
        elements.set(id, makeEl(id));
      }
      return elements.get(id);
    },
    querySelectorAll(selector) {
      if (selector === '[data-install-tab]') return tabButtons.install;
      if (selector === '[data-demo-tab]') return tabButtons.demo;
      return [];
    },
  };

  const mockWindow = {
    localStorage: {
      getItem: (k) => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v)),
    },
    navigator: {
      clipboard: {
        writeText: async (text) => {
          copiedText = text;
        },
      },
    },
    getCopiedText: () => copiedText,
    getTheme: () => docTheme,
    getStorage: () => storage,
    tabButtons,
  };

  return { mockDocument, mockWindow };
}

test('packaging & assets: Cargo.toml excludes website and files contain zero Emoji', () => {
  const cargoToml = fs.readFileSync(path.join(repoRoot, 'Cargo.toml'), 'utf8');
  assert.match(cargoToml, /"website\/\*\*"/);

  const files = ['index.html', 'style.css', 'app.js'];
  const emojiRegex = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u;

  for (const file of files) {
    const fullPath = path.join(websiteDir, file);
    assert.ok(fs.existsSync(fullPath), `Missing website/${file}`);
    const content = fs.readFileSync(fullPath, 'utf8');
    assert.equal(emojiRegex.test(content), false, `website/${file} must not contain Emoji`);
  }
});

test('index.html structure: includes pre-paint theme script, install bar, live demo, and compare matrix', () => {
  const html = fs.readFileSync(path.join(websiteDir, 'index.html'), 'utf8');
  assert.match(html, /localStorage\.getItem\('rupost-theme'\)/);
  assert.match(html, /id="install-command"/);
  assert.match(html, /id="demo-doc-code"/);
  assert.match(html, /id="demo-term-output"/);
  assert.match(html, /id="btn-theme-toggle"/);
  assert.match(html, /--contract-baseline/);
  assert.match(html, /--incident-out/);
});

test('install tabs: switches commands safely and avoids curl | sh anti-pattern', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark');

  landing.initLanding({ document: mockDocument, window: mockWindow });

  const curlCmd = mockDocument.getElementById('install-command').textContent;
  assert.match(curlCmd, /-o \/tmp\/rupost-install\.sh && sh \/tmp\/rupost-install\.sh/);
  assert.equal(/curl[^|\n]*\|\s*sh/.test(curlCmd), false);

  landing.selectInstallMethod('binstall', { document: mockDocument });
  assert.equal(mockDocument.getElementById('install-command').textContent, 'cargo binstall rupost');
  assert.equal(mockWindow.tabButtons.install[1].classList.contains('active'), true);
  assert.equal(mockWindow.tabButtons.install[0].classList.contains('active'), false);

  landing.selectInstallMethod('cargo', { document: mockDocument });
  assert.equal(mockDocument.getElementById('install-command').textContent, 'cargo install rupost');

  // Unknown method should keep current valid command without throwing
  landing.selectInstallMethod('unknown-method', { document: mockDocument });
  assert.equal(mockDocument.getElementById('install-command').textContent, 'cargo install rupost');
});

test('clipboard: copyInstallCommand writes active command and updates button label', async () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark');

  landing.initLanding({ document: mockDocument, window: mockWindow });
  landing.selectInstallMethod('binstall', { document: mockDocument });

  const ok = await landing.copyInstallCommand({ document: mockDocument, window: mockWindow });
  assert.equal(ok, true);
  assert.equal(mockWindow.getCopiedText(), 'cargo binstall rupost');
  assert.equal(mockDocument.getElementById('btn-copy-install').textContent, '[COPIED]');
});

test('live demo: switches between living, drift, and incident scenarios', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark');

  landing.initLanding({ document: mockDocument, window: mockWindow });

  landing.selectDemoTab('drift', { document: mockDocument });
  assert.match(mockDocument.getElementById('demo-term-title').textContent, /contract-baseline/);
  assert.match(mockDocument.getElementById('demo-term-output').textContent, /DRIFT/i);

  landing.selectDemoTab('incident', { document: mockDocument });
  assert.match(mockDocument.getElementById('demo-term-title').textContent, /--incident-out/);
  assert.match(mockDocument.getElementById('demo-term-output').textContent, /manifest\.json/);
  assert.match(mockDocument.getElementById('demo-term-output').textContent, /repro\.http/);
});

test('theme toggle: switches dark <-> light and persists to localStorage', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark');

  landing.initLanding({ document: mockDocument, window: mockWindow });
  assert.equal(mockDocument.getElementById('btn-theme-toggle').textContent, '[THEME: DARK]');

  const next = landing.toggleTheme({ document: mockDocument, window: mockWindow });
  assert.equal(next, 'light');
  assert.equal(mockWindow.getTheme(), 'light');
  assert.equal(mockWindow.getStorage().get('rupost-theme'), 'light');
  assert.equal(mockDocument.getElementById('btn-theme-toggle').textContent, '[THEME: LIGHT]');
});
