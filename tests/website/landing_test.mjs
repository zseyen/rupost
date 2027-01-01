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

function createMockLandingDom(initialTheme = 'dark', initialLang = 'en') {
  const elements = new Map();
  const tabButtons = {
    install: [],
    demo: [],
  };
  const i18nNodes = [];
  let docTheme = initialTheme;
  let docLang = initialLang;
  const storage = new Map();
  let copiedText = null;

  function makeEl(id, dataset = {}) {
    return {
      id,
      href: '',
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

  for (const method of ['curl', 'source']) {
    tabButtons.install.push(makeEl(`install-tab-${method}`, { installTab: method }));
  }
  for (const scene of ['living', 'drift', 'incident']) {
    tabButtons.demo.push(makeEl(`demo-tab-${scene}`, { demoTab: scene }));
  }
  for (const key of ['nav.examples', 'hero.title', 'quickstart.title', 'ci.title', 'nongoals.title', 'examples.title']) {
    i18nNodes.push(makeEl(`i18n-${key}`, { i18n: key }));
  }

  const mockDocument = {
    documentElement: {
      getAttribute(k) {
        if (k === 'data-theme') return docTheme;
        if (k === 'lang') return docLang;
        return null;
      },
      setAttribute(k, v) {
        if (k === 'data-theme') docTheme = String(v);
        if (k === 'lang') docLang = String(v);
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
      if (selector === '[data-i18n]') return i18nNodes;
      return [];
    },
  };

  const mockWindow = {
    localStorage: {
      getItem: (k) => (storage.has(k) ? storage.get(k) : null),
      setItem: (k, v) => storage.set(k, String(v)),
    },
    navigator: {
      language: 'en-US',
      clipboard: {
        writeText: async (text) => {
          copiedText = text;
        },
      },
    },
    getCopiedText: () => copiedText,
    getTheme: () => docTheme,
    getLang: () => docLang,
    getStorage: () => storage,
    tabButtons,
    i18nNodes,
  };

  return { mockDocument, mockWindow };
}

test('packaging & assets: Cargo.toml excludes website and files contain zero Emoji', () => {
  const cargoToml = fs.readFileSync(path.join(repoRoot, 'Cargo.toml'), 'utf8');
  assert.match(cargoToml, /"website\/\*\*"/);

  const files = ['index.html', 'style.css', 'app.js', '.nojekyll', 'robots.txt', 'sitemap.xml', 'llms.txt'];
  const emojiRegex = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u;

  for (const file of files) {
    const fullPath = path.join(websiteDir, file);
    assert.ok(fs.existsSync(fullPath), `Missing website/${file}`);
    const content = fs.readFileSync(fullPath, 'utf8');
    assert.equal(emojiRegex.test(content), false, `website/${file} must not contain Emoji`);
  }
});

test('license & GitHub Pages config: metadata, dual-license links, SEO files, and workflow test gate', () => {
  const html = fs.readFileSync(path.join(websiteDir, 'index.html'), 'utf8');
  assert.match(html, /<meta name="license" content="MIT OR Apache-2\.0">/);
  assert.match(html, /<link rel="canonical" href="https:\/\/zseyen\.github\.io\/rupost\/">/);
  assert.match(html, /property="og:title"/);
  assert.match(html, /https:\/\/github\.com\/zseyen\/rupost\/blob\/main\/LICENSE-MIT/);
  assert.match(html, /https:\/\/github\.com\/zseyen\/rupost\/blob\/main\/LICENSE-APACHE/);

  const robots = fs.readFileSync(path.join(websiteDir, 'robots.txt'), 'utf8');
  assert.match(robots, /Sitemap:\s*https:\/\/zseyen\.github\.io\/rupost\/sitemap\.xml/);

  const sitemap = fs.readFileSync(path.join(websiteDir, 'sitemap.xml'), 'utf8');
  assert.match(sitemap, /https:\/\/zseyen\.github\.io\/rupost\//);
  assert.match(sitemap, /https:\/\/zseyen\.github\.io\/rupost\/llms\.txt/);

  const rootLlms = fs.readFileSync(path.join(repoRoot, 'llms.txt'), 'utf8');
  const websiteLlms = fs.readFileSync(path.join(websiteDir, 'llms.txt'), 'utf8');
  assert.equal(websiteLlms, rootLlms);
  assert.match(rootLlms, /README\.md/);
  assert.match(rootLlms, /README\.zh-CN\.md/);
  assert.equal(/README is mostly in Chinese|README being Chinese/.test(rootLlms), false);

  const pagesYml = fs.readFileSync(path.join(repoRoot, '.github/workflows/pages.yml'), 'utf8');
  assert.match(pagesYml, /node --test tests\/website\/landing_test\.mjs/);
  assert.match(pagesYml, /actions\/deploy-pages@v4/);
  assert.match(pagesYml, /cp llms\.txt website\/llms\.txt/);
});

test('index.html structure: includes quickstart, CI YAML, zero-migration, non-goals, and example links', () => {
  const html = fs.readFileSync(path.join(websiteDir, 'index.html'), 'utf8');
  assert.match(html, /localStorage\.getItem\('rupost-theme'\)/);
  assert.match(html, /id="install-command"/);
  assert.match(html, /id="demo-doc-code"/);
  assert.match(html, /id="demo-term-output"/);
  assert.match(html, /id="demo-example-link"/);
  assert.match(html, /id="btn-theme-toggle"/);
  assert.match(html, /id="btn-lang-toggle"/);
  assert.match(html, /id="quickstart"/);
  assert.match(html, /id="ci-integration"/);
  assert.match(html, /id="non-goals"/);
  assert.match(html, /VS Code REST Client/);
  assert.match(html, /--contract-strict/);
  assert.match(html, /https:\/\/github\.com\/zseyen\/rupost\/tree\/main\/examples/);

  // Must not advertise unpublished crates.io install commands
  assert.equal(/cargo binstall/.test(html), false);
  assert.equal(/cargo install rupost/.test(html), false);
});

test('demo syntax fidelity: uses real executable examples syntax (no $. or @capture =)', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');

  for (const [key, scene] of Object.entries(landing.DEMO_SCENES)) {
    assert.equal(/\$\./.test(scene.docCode), false, `Scene ${key} must not use invalid $. syntax`);
    assert.equal(/@capture\s+\w+\s*=/.test(scene.docCode), false, `Scene ${key} must use '@capture x from body.y'`);
  }

  assert.match(landing.DEMO_SCENES.living.docCode, /@capture origin_url from body\.url/);
  assert.match(landing.DEMO_SCENES.living.docCode, /@assert body\.headers\.X-Origin-Url\.0 contains/);
  assert.match(landing.DEMO_SCENES.drift.termTitle, /--contract-baseline/);
  assert.match(landing.DEMO_SCENES.drift.termTitle, /--contract-strict/);
  assert.match(landing.DEMO_SCENES.incident.docCode, /@assert status == 418/);
});

test('syntax highlighting: escapes HTML entities and highlights status/keywords', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');

  assert.equal(typeof landing.renderHighlightedCode, 'function');
  const html = landing.renderHighlightedCode('[PASS] <script>\n@assert status == 200\n[DRIFT] mismatch');
  assert.equal(html.includes('<script>'), false);
  assert.match(html, /&lt;script&gt;/);
  assert.match(html, /tok-pass/);
  assert.match(html, /tok-fail/);
  assert.match(html, /tok-dir/);
});

test('install tabs: switches between curl and source build without crates.io commands', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark', 'en');

  landing.initLanding({ document: mockDocument, window: mockWindow });

  const curlCmd = mockDocument.getElementById('install-command').textContent;
  assert.match(curlCmd, /-o \/tmp\/rupost-install\.sh && sh \/tmp\/rupost-install\.sh/);
  assert.equal(/curl[^|\n]*\|\s*sh/.test(curlCmd), false);
  assert.equal(Object.prototype.hasOwnProperty.call(landing.INSTALL_COMMANDS, 'binstall'), false);

  landing.selectInstallMethod('source', { document: mockDocument });
  assert.match(
    mockDocument.getElementById('install-command').textContent,
    /git clone https:\/\/github\.com\/zseyen\/rupost\.git && cd rupost && cargo install --path \./
  );
  assert.equal(mockWindow.tabButtons.install[1].classList.contains('active'), true);
});

test('clipboard: copyInstallCommand writes active command and updates button label', async () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark', 'en');

  landing.initLanding({ document: mockDocument, window: mockWindow });
  landing.selectInstallMethod('source', { document: mockDocument });

  const ok = await landing.copyInstallCommand({ document: mockDocument, window: mockWindow });
  assert.equal(ok, true);
  assert.match(mockWindow.getCopiedText(), /cargo install --path \./);
  assert.equal(mockDocument.getElementById('btn-copy-install').textContent, '[COPIED]');
});

test('live demo: switches scenarios and updates corresponding example link', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark', 'en');

  landing.initLanding({ document: mockDocument, window: mockWindow });
  assert.match(mockDocument.getElementById('demo-example-link').href, /examples\/showcase\/httpbingo\.md/);

  landing.selectDemoTab('drift', { document: mockDocument });
  assert.match(mockDocument.getElementById('demo-term-title').textContent, /--contract-strict/);
  assert.match(mockDocument.getElementById('demo-term-output').innerHTML, /DRIFT/i);

  landing.selectDemoTab('incident', { document: mockDocument });
  assert.match(mockDocument.getElementById('demo-term-title').textContent, /--incident-out/);
  assert.match(mockDocument.getElementById('demo-term-output').innerHTML, /manifest\.json/);
  assert.match(mockDocument.getElementById('demo-example-link').href, /httpbingo_failure_demo\.md/);
});

test('i18n toggle: switches en <-> zh, updates DOM text, html lang, and persists to localStorage', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark', 'en');

  landing.initLanding({ document: mockDocument, window: mockWindow });
  assert.equal(mockDocument.getElementById('btn-lang-toggle').textContent, '[LANG: EN]');
  assert.equal(mockWindow.i18nNodes[0].textContent, 'Examples');

  const nextLang = landing.toggleLang({ document: mockDocument, window: mockWindow });
  assert.equal(nextLang, 'zh');
  assert.equal(mockWindow.getLang(), 'zh');
  assert.equal(mockWindow.getStorage().get('rupost-lang'), 'zh');
  assert.equal(mockDocument.getElementById('btn-lang-toggle').textContent, '[LANG: ZH]');
  assert.equal(mockWindow.i18nNodes[0].textContent, '示例集');
});

test('theme toggle: switches dark <-> light and persists to localStorage', () => {
  const require = createRequire(import.meta.url);
  const landing = require('../../website/app.js');
  const { mockDocument, mockWindow } = createMockLandingDom('dark', 'en');

  landing.initLanding({ document: mockDocument, window: mockWindow });
  assert.equal(mockDocument.getElementById('btn-theme-toggle').textContent, '[THEME: DARK]');

  const next = landing.toggleTheme({ document: mockDocument, window: mockWindow });
  assert.equal(next, 'light');
  assert.equal(mockWindow.getTheme(), 'light');
  assert.equal(mockWindow.getStorage().get('rupost-theme'), 'light');
  assert.equal(mockDocument.getElementById('btn-theme-toggle').textContent, '[THEME: LIGHT]');
});
