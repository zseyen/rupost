// RuPost Landing Page Controller (Zero-Dependency Vanilla JS)

(function (globalScope) {
  'use strict';

  const INSTALL_COMMANDS = {
    curl: 'curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh && sh /tmp/rupost-install.sh',
    source: 'git clone https://github.com/zseyen/rupost.git && cd rupost && cargo install --path .',
  };

  const I18N = {
    en: {
      'nav.demo': 'Demo',
      'nav.compare': 'Compare',
      'nav.pillars': 'Architecture',
      'nav.examples': 'Examples',
      'nav.docs': 'Docs [->]',
      'hero.kicker': '[LOCAL-FIRST / DOCUMENT-DRIVEN / RUST]',
      'hero.title': 'Living .md docs as API regression tests. Redacted replay bundles when CI fails.',
      'hero.subtitle': 'RuPost verifies API behavior directly from Markdown and .http documents alongside your code. The deliverable is the living doc and the repro bundle — not another heavy GUI client.',
      'install.tab.curl': 'curl (macOS / Linux)',
      'install.tab.source': 'Build from Source (git)',
      'install.meta.sha': 'SHA-256 verified binary',
      'install.meta.single': 'Single static executable',
      'install.meta.releases': 'GitHub Releases [->]',
      'demo.tag': '[01 / INTERACTIVE WORKFLOW]',
      'demo.title': 'One living document. Three failure-proof outcomes.',
      'demo.tab.living': '[1] Living .md Test',
      'demo.tab.drift': '[2] Contract Drift Gate',
      'demo.tab.incident': '[3] Incident Bundle',
      'demo.openExample': '[OPEN EXAMPLE ->]',
      'compare.tag': '[02 / WHY RUPOST]',
      'compare.title': 'Built for the gap between CLI runners and GUI clients.',
      'compare.th.cap': 'Capability',
      'compare.r1.cap': 'Executable .md Living Docs',
      'compare.r1.ru': '[x] Native .md + .http',
      'compare.r2.cap': '--contract-baseline Drift Gate',
      'compare.r2.ru': '[x] Built-in CI Gate',
      'compare.r3.cap': '--incident-out Repro Bundle',
      'compare.r3.ru': '[x] Redacted + SHA-256',
      'compare.r4.cap': 'Execution Surfaces',
      'compare.r5.cap': 'Plugin Extension Model',
      'compare.r5.ru': '[x] Stdio IPC (Any Lang)',
      'pillars.tag': '[03 / CORE ARCHITECTURE]',
      'pillars.title': 'Minimal surface. Deterministic verification.',
      'pillars.w1.title': 'Review prose and assertions in one PR',
      'pillars.w1.desc': 'Embed runnable HTTP blocks inside Markdown. Catch silent API drift with --contract-baseline before undocumented schema changes hit production.',
      'pillars.w2.title': 'Hand off a bundle, not a screenshot',
      'pillars.w2.desc': 'When a check fails, --incident-out emits a SHA-256 verified directory with redacted snapshots and repro.http ready for rupost replay.',
      'pillars.w3.title': 'CLI in CI. TUI & Web locally.',
      'pillars.w3.desc': 'Run headless in GitHub Actions, inspect timing waterfalls in the Ratatui TUI, or browse interactive docs in the embedded Axum Web Workbench.',
      'examples.tag': '[04 / REAL EXAMPLES]',
      'examples.title': 'Explore runnable suites in the repository.',
      'examples.browseAll': 'Browse All Examples [->]',
      'examples.c1.title': 'Dogfood Living Doc Showcase',
      'examples.c1.desc': 'Real public API regression suite with JSONPath assertions, header checks, and variable capture chains.',
      'examples.c2.title': 'Drift & Incident Bundle Demo',
      'examples.c2.desc': 'Intentional assertion failure producing manifest.json, redacted snapshot, and replayable repro.http.',
      'examples.c3.title': 'Incident Bundle & Replay',
      'examples.c3.desc': 'End-to-end failure handoff example demonstrating credential redaction and SHA-256 verification.',
      'examples.c4.title': 'Full Lifecycle Suite',
      'examples.c4.desc': 'Multi-step workflows, environment layering, assertions, and CI-ready execution patterns.',
      'footer.copy': 'RuPost — MIT License — Built in Rust',
      'footer.examples': 'Examples',
    },
    zh: {
      'nav.demo': '交互演示',
      'nav.compare': '定位对比',
      'nav.pillars': '核心架构',
      'nav.examples': '示例集',
      'nav.docs': '文档 [->]',
      'hero.kicker': '[本地优先 / 文档驱动 / RUST 单二进制]',
      'hero.title': '把 .md 活文档变成 API 回归测试；CI 失败时一键产出脱敏复现包。',
      'hero.subtitle': 'RuPost 直接从代码库旁边的 Markdown 与 .http 文档执行接口验收。交付物是“活文档”和“可重放复现包”，而不是又一个笨重的桌面客户端。',
      'install.tab.curl': 'curl 安装 (macOS / Linux)',
      'install.tab.source': '源码编译安装 (git)',
      'install.meta.sha': 'SHA-256 强校验二进制',
      'install.meta.single': '单二进制零运行时依赖',
      'install.meta.releases': '查看 Releases 产物 [->]',
      'demo.tag': '[01 / 交互式工作流]',
      'demo.title': '一份活文档，覆盖三种工程闭环。',
      'demo.tab.living': '[1] .md 活文档验收',
      'demo.tab.drift': '[2] 契约漂移门禁',
      'demo.tab.incident': '[3] 脱敏复现包',
      'demo.openExample': '[查看仓库示例 ->]',
      'compare.tag': '[02 / 为什么选择 RUPOST]',
      'compare.title': '补齐 CLI 执行器与桌面 GUI 客户端之间的空白交集。',
      'compare.th.cap': '核心能力',
      'compare.r1.cap': '可执行 .md 活文档',
      'compare.r1.ru': '[x] 原生支持 .md + .http',
      'compare.r2.cap': '--contract-baseline 契约漂移门禁',
      'compare.r2.ru': '[x] 内置 CI 门禁拦截',
      'compare.r3.cap': '--incident-out 失败复现包',
      'compare.r3.ru': '[x] 自动脱敏 + SHA-256',
      'compare.r4.cap': '交互形态',
      'compare.r5.cap': '插件扩展机制',
      'compare.r5.ru': '[x] Stdio IPC (任意语言)',
      'pillars.tag': '[03 / 核心支柱]',
      'pillars.title': '极简表面积，确定性验证。',
      'pillars.w1.title': '在同一个 PR 里同时审文案与断言',
      'pillars.w1.desc': '在 Markdown 中直接嵌入可执行 HTTP 块，结合 --contract-baseline 在上线前拦截“改了接口却没改文档”的静默漂移。',
      'pillars.w2.title': '移交复现包，而不是截图',
      'pillars.w2.desc': 'CI 失败时，--incident-out 自动产出带 SHA-256 校验的脱敏目录与 repro.http，开发本机可直接 rupost replay 一键重放。',
      'pillars.w3.title': 'CI 跑 CLI，本地用 TUI 与 Web 工作台',
      'pillars.w3.desc': '流水线中无头执行，本地可在 Ratatui 终端查看时延瀑布，或启动内置 Axum Web 工作台进行交互式调试。',
      'examples.tag': '[04 / 仓库真实示例]',
      'examples.title': '直接跳转查看仓库中的可运行示例集。',
      'examples.browseAll': '浏览全部示例 [->]',
      'examples.c1.title': '官方自证活文档 Showcase',
      'examples.c1.desc': '针对真实公共 API 的回归文档套件，包含 JSONPath 断言、Header 校验与变量捕获链。',
      'examples.c2.title': '契约漂移与复现包演示',
      'examples.c2.desc': '故意触发断言失败，演示自动产出 manifest.json、脱敏快照与可重放 repro.http。',
      'examples.c3.title': '复现包生成与重放专题',
      'examples.c3.desc': '端到端失败移交示例，展示敏感凭据自动脱敏与 SHA-256 工件验真。',
      'examples.c4.title': '全生命周期演示套件',
      'examples.c4.desc': '涵盖多步工作流、环境分层、复杂断言与面向 CI 的标准组织模式。',
      'footer.copy': 'RuPost — MIT 开源协议 — Rust 构建',
      'footer.examples': '示例集',
    },
  };

  const DEMO_SCENES = {
    living: {
      docTitle: 'DOC: examples/showcase/httpbingo.md',
      exampleUrl: 'https://github.com/zseyen/rupost/blob/main/examples/showcase/httpbingo.md',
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
      docTitle: 'DOC: examples/showcase/github_api.md',
      exampleUrl: 'https://github.com/zseyen/rupost/blob/main/examples/showcase/github_api.md',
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
      exampleUrl: 'https://github.com/zseyen/rupost/blob/main/examples/showcase/httpbingo_failure_demo.md',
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
  let activeLang = 'en';

  function resolveEnv(env) {
    return {
      doc: (env && env.document) || (typeof document !== 'undefined' ? document : null),
      win: (env && env.window) || (typeof window !== 'undefined' ? window : null),
    };
  }

  function detectInitialLang(doc, win) {
    if (doc && doc.documentElement) {
      const attr = doc.documentElement.getAttribute('lang');
      if (attr === 'zh' || attr === 'en') return attr;
    }
    if (win && win.localStorage) {
      try {
        const saved = win.localStorage.getItem('rupost-lang');
        if (saved === 'zh' || saved === 'en') return saved;
      } catch (e) {}
    }
    if (win && win.navigator && typeof win.navigator.language === 'string') {
      if (win.navigator.language.toLowerCase().startsWith('zh')) return 'zh';
    }
    return 'en';
  }

  function applyLang(lang, env) {
    activeLang = lang === 'zh' ? 'zh' : 'en';
    const { doc } = resolveEnv(env);
    if (!doc) return activeLang;

    if (doc.documentElement) {
      doc.documentElement.setAttribute('lang', activeLang);
    }

    const dict = I18N[activeLang];
    const nodes = doc.querySelectorAll('[data-i18n]');
    for (const node of nodes) {
      const key = node.dataset && node.dataset.i18n;
      if (key && Object.prototype.hasOwnProperty.call(dict, key)) {
        node.textContent = dict[key];
      }
    }

    const langBtn = doc.getElementById('btn-lang-toggle');
    if (langBtn) {
      langBtn.textContent = activeLang === 'zh' ? '[LANG: ZH]' : '[LANG: EN]';
    }

    return activeLang;
  }

  function toggleLang(env) {
    const { doc, win } = resolveEnv(env);
    const next = activeLang === 'en' ? 'zh' : 'en';
    applyLang(next, { document: doc, window: win });
    if (win && win.localStorage) {
      try {
        win.localStorage.setItem('rupost-lang', next);
      } catch (e) {}
    }
    return next;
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
    const exampleLink = doc.getElementById('demo-example-link');

    if (docTitle) docTitle.textContent = scene.docTitle;
    if (docCode) docCode.textContent = scene.docCode;
    if (termTitle) termTitle.textContent = scene.termTitle;
    if (termOutput) termOutput.textContent = scene.termOutput;
    if (exampleLink && scene.exampleUrl) exampleLink.href = scene.exampleUrl;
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
    const { doc, win } = resolveEnv(env);
    syncThemeButton(doc);
    applyLang(detectInitialLang(doc, win), env);
    selectInstallMethod('curl', env);
    selectDemoTab('living', env);
  }

  if (typeof document !== 'undefined') {
    document.addEventListener('DOMContentLoaded', () => initLanding());
  }

  const exported = {
    INSTALL_COMMANDS,
    DEMO_SCENES,
    I18N,
    initLanding,
    applyLang,
    toggleLang,
    toggleTheme,
    selectInstallMethod,
    copyInstallCommand,
    selectDemoTab,
  };

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = exported;
  } else {
    globalScope.toggleLang = () => exported.toggleLang();
    globalScope.toggleTheme = () => exported.toggleTheme();
    globalScope.selectInstallMethod = (m) => exported.selectInstallMethod(m);
    globalScope.copyInstallCommand = () => exported.copyInstallCommand();
    globalScope.selectDemoTab = (s) => exported.selectDemoTab(s);
  }
})(typeof globalThis !== 'undefined' ? globalThis : this);
