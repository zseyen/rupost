// RuPost Landing Page Controller (Zero-Dependency Vanilla JS)

(function (globalScope) {
  'use strict';

  const INSTALL_COMMANDS = {
    curl: 'curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh && sh /tmp/rupost-install.sh',
    source: 'git clone https://github.com/zseyen/rupost.git && cd rupost && cargo install --path .',
  };

  const I18N = {
    en: {
      'nav.quickstart': 'Quickstart',
      'nav.demo': 'Demo',
      'nav.compare': 'Compare',
      'nav.ci': 'CI',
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
      'quickstart.tag': '[01 / 30-SECOND WORKFLOW]',
      'quickstart.title': 'From zero to verified contract in three commands.',
      'quickstart.s1.title': 'Send without creating files',
      'quickstart.s1.desc': 'curl/HTTPie style inline requests with built-in timing waterfalls.',
      'quickstart.s2.title': 'Reuse existing .http or init',
      'quickstart.s2.desc': 'Compatible with VS Code REST Client and JetBrains HTTP Client .http syntax.',
      'quickstart.s3.title': 'Run in CI, TUI, or Web',
      'quickstart.s3.desc': 'Headless CLI for pipelines, Ratatui TUI & Axum Web Workbench for local debugging.',
      'demo.tag': '[02 / VERIFIED SHOWCASE DEMO]',
      'demo.title': 'Real executable examples. Three failure-proof outcomes.',
      'demo.tab.living': '[1] Living .md Test',
      'demo.tab.drift': '[2] Contract Drift Gate',
      'demo.tab.incident': '[3] Incident Bundle',
      'demo.openExample': '[OPEN EXAMPLE ->]',
      'compare.tag': '[03 / WHY RUPOST]',
      'compare.title': 'Built for the gap between CLI runners and GUI clients.',
      'compare.th.cap': 'Capability',
      'compare.r1.cap': 'Executable .md & .http Docs',
      'compare.r1.ru': '[x] Native .md + .http',
      'compare.r2.cap': '--contract-strict Drift Gate',
      'compare.r2.ru': '[x] Built-in CI Gate',
      'compare.r3.cap': '--incident-out Repro Bundle',
      'compare.r3.ru': '[x] Redacted + SHA-256',
      'compare.r4.cap': 'Cross-File DAG & @mock-when',
      'compare.r4.ru': '[x] DAG + Same-Source Mock',
      'compare.r5.cap': 'SSE / WebSocket Assertions',
      'compare.r5.ru': '[x] Scripted Stream Assert',
      'compare.r6.cap': 'Execution Surfaces',
      'ci.tag': '[04 / CI GATE & HONEST BOUNDARIES]',
      'ci.title': 'Drop into GitHub Actions. Know what RuPost is — and is not.',
      'nongoals.kicker': '[HONEST BOUNDARIES / NON-GOALS]',
      'nongoals.title': 'What RuPost explicitly does NOT do',
      'nongoals.b1': '[NO] Not a Postman-style GUI platform — docs and failure artifacts live in Git.',
      'nongoals.b2': '[NO] No GraphQL, gRPC, or HTTP/3 — focused strictly on HTTP/REST, SSE, and WebSocket verification.',
      'nongoals.b3': '[NO] Not a load/stress generator — deterministic correctness and contract drift come first.',
      'nongoals.b4': '[NO] Zero AI runtime dependency in test execution — AI assists only offline authoring and triage.',
      'examples.tag': '[05 / REAL EXAMPLES]',
      'examples.title': 'Explore runnable suites in the repository.',
      'examples.browseAll': 'Browse All Examples [->]',
      'examples.c1.title': 'Dogfood Living Doc Showcase',
      'examples.c1.desc': 'Real public API regression suite with JSONPath assertions, header checks, and @capture chains.',
      'examples.c2.title': 'Drift & Incident Bundle Demo',
      'examples.c2.desc': 'Intentional assertion failure producing manifest.json, redacted snapshot, and replayable repro.http.',
      'examples.c3.title': 'Incident Bundle & Replay',
      'examples.c3.desc': 'End-to-end failure handoff example demonstrating credential redaction and SHA-256 verification.',
      'examples.c4.title': 'Full Lifecycle Suite',
      'examples.c4.desc': 'Multi-step workflows, environment layering, assertions, and CI-ready execution patterns.',
      'footer.copy': 'RuPost — Dual-licensed (MIT OR Apache-2.0) — Built in Rust',
      'footer.examples': 'Examples',
    },
    zh: {
      'nav.quickstart': '快速上手',
      'nav.demo': '实况演示',
      'nav.compare': '定位对比',
      'nav.ci': 'CI 门禁',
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
      'quickstart.tag': '[01 / 30 秒极速上手]',
      'quickstart.title': '三条命令完成从零到契约验证的最小闭环。',
      'quickstart.s1.title': '免建文件直接发包',
      'quickstart.s1.desc': '支持 curl/HTTPie 风格内联请求，内置请求耗时瀑布图。',
      'quickstart.s2.title': '存量 .http 零迁移复用',
      'quickstart.s2.desc': '兼容 VS Code REST Client 与 JetBrains HTTP Client 语法，或直接导入 curl。',
      'quickstart.s3.title': 'CLI / TUI / Web 三模运行',
      'quickstart.s3.desc': 'CI 中无头执行，本地可用 Ratatui 终端与内置 Web 工作台交互调试。',
      'demo.tag': '[02 / 仓库实证演示]',
      'demo.title': '直接取自 examples/showcase/ 的可执行示例与三种闭环。',
      'demo.tab.living': '[1] .md 活文档验收',
      'demo.tab.drift': '[2] 契约漂移门禁',
      'demo.tab.incident': '[3] 脱敏复现包',
      'demo.openExample': '[查看仓库示例 ->]',
      'compare.tag': '[03 / 为什么选择 RUPOST]',
      'compare.title': '补齐 CLI 执行器与桌面 GUI 客户端之间的空白交集。',
      'compare.th.cap': '核心能力',
      'compare.r1.cap': '可执行 .md 与 .http 活文档',
      'compare.r1.ru': '[x] 原生支持 .md + .http',
      'compare.r2.cap': '--contract-strict 契约漂移门禁',
      'compare.r2.ru': '[x] 内置 CI 门禁拦截',
      'compare.r3.cap': '--incident-out 失败复现包',
      'compare.r3.ru': '[x] 自动脱敏 + SHA-256',
      'compare.r4.cap': '跨文件 DAG 编排与 @mock-when',
      'compare.r4.ru': '[x] 拓扑编排 + 同源 Mock',
      'compare.r5.cap': 'SSE / WebSocket 流式断言',
      'compare.r5.ru': '[x] 剧本级流式断言',
      'compare.r6.cap': '交互形态',
      'ci.tag': '[04 / CI 接入与诚实边界]',
      'ci.title': '6 行接入 GitHub Actions，同时坦诚告知边界。',
      'nongoals.kicker': '[诚实边界 / NON-GOALS]',
      'nongoals.title': 'RuPost 明确“不做”的事情',
      'nongoals.b1': '[NO] 不做重型 Postman 平台 — 文档与失败工件全部留在 Git 仓库中。',
      'nongoals.b2': '[NO] 不做 GraphQL / gRPC / HTTP/3 — 专注 HTTP/REST、SSE 与 WebSocket 回归验证。',
      'nongoals.b3': '[NO] 不做压测工具 — 确定性正确性与契约漂移门禁优先。',
      'nongoals.b4': '[NO] 运行期零 AI 强依赖 — AI 仅作为脱敏约束下的离线创作与分诊辅助。',
      'examples.tag': '[05 / 仓库真实示例]',
      'examples.title': '直接跳转查看仓库中的可运行示例集。',
      'examples.browseAll': '浏览全部示例 [->]',
      'examples.c1.title': '官方自证活文档 Showcase',
      'examples.c1.desc': '针对真实公共 API 的回归文档套件，包含 JSONPath 断言、Header 校验与 @capture 捕获链。',
      'examples.c2.title': '契约漂移与复现包演示',
      'examples.c2.desc': '故意触发断言失败，演示自动产出 manifest.json、脱敏快照与可重放 repro.http。',
      'examples.c3.title': '复现包生成与重放专题',
      'examples.c3.desc': '端到端失败移交示例，展示敏感凭据自动脱敏与 SHA-256 工件验真。',
      'examples.c4.title': '全生命周期演示套件',
      'examples.c4.desc': '涵盖多步工作流、环境分层、复杂断言与面向 CI 的标准组织模式。',
      'footer.copy': 'RuPost — MIT OR Apache-2.0 双重开源协议 — Rust 构建',
      'footer.examples': '示例集',
    },
  };

  // All snippets below are taken directly from verified repository examples
  const DEMO_SCENES = {
    living: {
      docTitle: 'DOC: examples/showcase/httpbingo.md',
      exampleUrl: 'https://github.com/zseyen/rupost/blob/main/examples/showcase/httpbingo.md',
      docCode: [
        '## Capture & Reuse Chain',
        '',
        '@name capture-origin',
        'GET https://httpbingo.org/get',
        '@assert status == 200',
        '@capture origin_url from body.url',
        '',
        '@name use-captured',
        'GET https://httpbingo.org/headers',
        'X-Origin-Url: {{origin_url}}',
        '@assert status == 200',
        '@assert body.headers.X-Origin-Url.0 contains "httpbingo.org"',
      ].join('\n'),
      termTitle: '$ rupost test examples/showcase/httpbingo.md',
      badgeText: 'EXIT 0',
      badgeClass: 'status-pass',
      termOutput: [
        '[PASS] capture-origin (41ms)',
        '  + assert status == 200                  [OK]',
        '  + capture origin_url = "https://httpbingo.org/get"',
        '[PASS] use-captured (38ms)',
        '  + assert status == 200                  [OK]',
        '  + assert body.headers.X-Origin-Url.0 contains "httpbingo.org" [OK]',
        '',
        'Summary: 6 passed, 0 failed (100% pass)',
      ].join('\n'),
    },
    drift: {
      docTitle: 'DOC: examples/showcase/github_api.md',
      exampleUrl: 'https://github.com/zseyen/rupost/blob/main/examples/showcase/github_api.md',
      docCode: [
        '## Repository Metadata Contract',
        '',
        '@name repo-meta',
        'GET https://api.github.com/repos/rust-lang/rust',
        '@assert status == 200',
        '@assert body.full_name == "rust-lang/rust"',
        '@assert body.stargazers_count exists',
        '',
        '@name api-root',
        'GET https://api.github.com',
        '@assert status == 200',
      ].join('\n'),
      termTitle: '$ rupost test examples/showcase/github_api.md --contract-baseline baseline.json --contract-strict',
      badgeText: 'EXIT 1',
      badgeClass: 'status-fail',
      termOutput: [
        '[DRIFT] Contract drift detected against baseline.json (--contract-strict)',
        '  ! repo-meta:',
        '    - status: passed -> failed (or missing baseline entry)',
        '    - baseline.json kept unchanged to prevent silent drift absorption',
        '',
        'CI Gate blocked merge (exit 1): update doc or fix API implementation.',
      ].join('\n'),
    },
    incident: {
      docTitle: 'DOC: examples/showcase/httpbingo_failure_demo.md',
      exampleUrl: 'https://github.com/zseyen/rupost/blob/main/examples/showcase/httpbingo_failure_demo.md',
      docCode: [
        '## Intentional Contract Drift',
        '',
        '@name drift-demo',
        'GET https://httpbingo.org/get',
        '@assert status == 418',
        '',
        '@name control-green',
        'GET https://httpbingo.org/get',
        '@assert status == 200',
      ].join('\n'),
      termTitle: '$ rupost test examples/showcase/httpbingo_failure_demo.md --incident-out ./showcase-incident',
      badgeText: 'EXIT 1',
      badgeClass: 'status-fail',
      termOutput: [
        '[FAIL] drift-demo (expected status == 418, got 200)',
        '[PASS] control-green (39ms)  # isolated, failure does not spread',
        '',
        'Incident bundle emitted to ./showcase-incident:',
        '  +- manifest.json     (sha256 artifact digests)',
        '  +- report.json       (structured assertion diff)',
        '  +- snapshot.json     (redacted headers/tokens + repro.http)',
      ].join('\n'),
    },
  };

  let activeInstallMethod = 'curl';
  let activeLang = 'en';

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;');
  }

  function renderHighlightedCode(raw) {
    return escapeHtml(raw)
      .split('\n')
      .map((line) => {
        if (/^\s*#/.test(line)) {
          return `<span class="tok-comment">${line}</span>`;
        }
        return line
          .replace(/(\[(?:PASS|OK)\])/g, '<span class="tok-pass">$1</span>')
          .replace(/(\[(?:FAIL|DRIFT)\])/g, '<span class="tok-fail">$1</span>')
          .replace(/^(@(?:name|assert|capture))\b/g, '<span class="tok-dir">$1</span>')
          .replace(/^(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\b/g, '<span class="tok-method">$1</span>');
      })
      .join('\n');
  }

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
    if (docCode) docCode.innerHTML = renderHighlightedCode(scene.docCode);
    if (termTitle) termTitle.textContent = scene.termTitle;
    if (termOutput) termOutput.innerHTML = renderHighlightedCode(scene.termOutput);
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
    renderHighlightedCode,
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
