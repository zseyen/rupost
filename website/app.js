// RuPost Landing Page Controller (Zero-Dependency Vanilla JS)

(function (globalScope) {
  'use strict';

  const INSTALL_COMMANDS = {
    curl: 'curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh && sh /tmp/rupost-install.sh',
    binstall: 'cargo binstall rupost',
    cargo: 'cargo install rupost',
  };

  const DEMO_SCENES = {
    living: {
      docTitle: 'DOC: examples/showcase/httpbingo.md',
      docCode: [
        '### Get Echo & Capture Token',
        '```http',
        'GET https://httpbingo.org/get?env=ci',
        '@assert status == 200',
        '@assert $.args.env == "ci"',
        '@assert $.headers !contains "X-Debug-Leak"',
        '@capture origin = $.origin',
        '```',
      ].join('\n'),
      termTitle: '$ rupost test examples/showcase/httpbingo.md',
      badgeText: 'EXIT 0',
      badgeClass: 'status-pass',
      termOutput: [
        '[PASS] Get Echo & Capture Token (42ms)',
        '  + assert status == 200                  [OK]',
        '  + assert $.args.env == "ci"             [OK]',
        '  + assert $.headers !contains Leak       [OK (absent -> pass)]',
        '  + capture origin = "203.0.113.10"',
        '',
        'Summary: 1 passed, 0 failed (100% pass)',
      ].join('\n'),
    },
    drift: {
      docTitle: 'DOC: contracts/orders.md',
      docCode: [
        '### Create Order Contract',
        '```http',
        'POST {{base}}/api/v1/orders',
        'Content-Type: application/json',
        '',
        '{"sku": "pro-seat", "qty": 1}',
        '',
        '@assert status == 201',
        '@assert $.currency == "USD"',
        '```',
      ].join('\n'),
      termTitle: '$ rupost test contracts/orders.md --contract-baseline baseline.json',
      badgeText: 'EXIT 1',
      badgeClass: 'status-fail',
      termOutput: [
        '[DRIFT] Contract Drift Detected against baseline.json',
        '  ! POST /api/v1/orders',
        '    - expected field $.currency == "USD"',
        '    - actual   field $.currency_code = "USD" (undocumented rename)',
        '',
        'CI Gate blocked merge: update doc or fix API implementation.',
      ].join('\n'),
    },
    incident: {
      docTitle: 'DOC: examples/showcase/httpbingo_failure_demo.md',
      docCode: [
        '### Intentional Drift Probe',
        '```http',
        'GET https://httpbingo.org/status/200',
        'Authorization: Bearer {{api_token}}',
        '@assert status == 418',
        '```',
      ].join('\n'),
      termTitle: '$ rupost test failure_demo.md --incident-out ./incident-01',
      badgeText: 'EXIT 1',
      badgeClass: 'status-fail',
      termOutput: [
        '[FAIL] Intentional Drift Probe (status: 200 != 418)',
        '',
        'Incident bundle emitted to ./incident-01:',
        '  +- manifest.json     (sha256 artifact digests)',
        '  +- report.json       (structured assertion diff)',
        '  +- snapshot.json     (Authorization: [REDACTED])',
        '  +- repro.http        (ready for `rupost replay`)',
      ].join('\n'),
    },
  };

  let activeInstallMethod = 'curl';

  function resolveEnv(env) {
    return {
      doc: (env && env.document) || (typeof document !== 'undefined' ? document : null),
      win: (env && env.window) || (typeof window !== 'undefined' ? window : null),
    };
  }

  function syncThemeButton(doc) {
    if (!doc || !doc.documentElement) return 'dark';
    const current = doc.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
    const btn = doc.getElementById('btn-theme-toggle');
    if (btn) {
      btn.textContent = current === 'light' ? '[THEME: LIGHT]' : '[THEME: DARK]';
    }
    return current;
  }

  function toggleTheme(env) {
    const { doc, win } = resolveEnv(env);
    if (!doc || !doc.documentElement) return 'dark';
    const current = doc.documentElement.getAttribute('data-theme') === 'light' ? 'light' : 'dark';
    const next = current === 'dark' ? 'light' : 'dark';
    doc.documentElement.setAttribute('data-theme', next);
    if (win && win.localStorage) {
      try {
        win.localStorage.setItem('rupost-theme', next);
      } catch (e) {}
    }
    syncThemeButton(doc);
    return next;
  }

  function selectInstallMethod(method, env) {
    if (!Object.prototype.hasOwnProperty.call(INSTALL_COMMANDS, method)) {
      return activeInstallMethod;
    }
    activeInstallMethod = method;
    const { doc } = resolveEnv(env);
    if (!doc) return activeInstallMethod;

    const cmdEl = doc.getElementById('install-command');
    if (cmdEl) {
      cmdEl.textContent = INSTALL_COMMANDS[method];
    }

    const copyBtn = doc.getElementById('btn-copy-install');
    if (copyBtn) {
      copyBtn.textContent = '[COPY]';
    }

    const tabs = doc.querySelectorAll('[data-install-tab]');
    for (const tab of tabs) {
      const isMatch = tab.dataset && tab.dataset.installTab === method;
      tab.classList.toggle('active', Boolean(isMatch));
      tab.setAttribute('aria-selected', isMatch ? 'true' : 'false');
    }

    return activeInstallMethod;
  }

  async function copyInstallCommand(env) {
    const { doc, win } = resolveEnv(env);
    const cmd = INSTALL_COMMANDS[activeInstallMethod];
    let copied = false;

    if (win && win.navigator && win.navigator.clipboard && typeof win.navigator.clipboard.writeText === 'function') {
      try {
        await win.navigator.clipboard.writeText(cmd);
        copied = true;
      } catch (e) {
        copied = false;
      }
    }

    if (doc) {
      const btn = doc.getElementById('btn-copy-install');
      if (btn) {
        btn.textContent = copied ? '[COPIED]' : '[COPY FAILED]';
      }
    }
    return copied;
  }

  function selectDemoTab(sceneId, env) {
    if (!Object.prototype.hasOwnProperty.call(DEMO_SCENES, sceneId)) {
      return null;
    }
    const scene = DEMO_SCENES[sceneId];
    const { doc } = resolveEnv(env);
    if (!doc) return scene;

    const docTitle = doc.getElementById('demo-doc-title');
    const docCode = doc.getElementById('demo-doc-code');
    const termTitle = doc.getElementById('demo-term-title');
    const termBadge = doc.getElementById('demo-term-badge');
    const termOutput = doc.getElementById('demo-term-output');

    if (docTitle) docTitle.textContent = scene.docTitle;
    if (docCode) docCode.textContent = scene.docCode;
    if (termTitle) termTitle.textContent = scene.termTitle;
    if (termOutput) termOutput.textContent = scene.termOutput;
    if (termBadge) {
      termBadge.textContent = scene.badgeText;
      termBadge.classList.remove('status-pass', 'status-fail');
      termBadge.classList.add(scene.badgeClass);
    }

    const tabs = doc.querySelectorAll('[data-demo-tab]');
    for (const tab of tabs) {
      const isMatch = tab.dataset && tab.dataset.demoTab === sceneId;
      tab.classList.toggle('active', Boolean(isMatch));
      tab.setAttribute('aria-selected', isMatch ? 'true' : 'false');
    }

    return scene;
  }

  function initLanding(env) {
    const { doc } = resolveEnv(env);
    syncThemeButton(doc);
    selectInstallMethod('curl', env);
    selectDemoTab('living', env);
  }

  if (typeof document !== 'undefined') {
    document.addEventListener('DOMContentLoaded', () => initLanding());
  }

  const exported = {
    INSTALL_COMMANDS,
    DEMO_SCENES,
    initLanding,
    toggleTheme,
    selectInstallMethod,
    copyInstallCommand,
    selectDemoTab,
  };

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = exported;
  } else {
    globalScope.toggleTheme = () => exported.toggleTheme();
    globalScope.selectInstallMethod = (m) => exported.selectInstallMethod(m);
    globalScope.copyInstallCommand = () => exported.copyInstallCommand();
    globalScope.selectDemoTab = (s) => exported.selectDemoTab(s);
  }
})(typeof globalThis !== 'undefined' ? globalThis : this);
