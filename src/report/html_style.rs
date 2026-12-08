/// HTML 报告内嵌静态样式表（从 `html.rs` 拆出以保持渲染逻辑模块简洁）。
pub(super) fn embedded_css() -> &'static str {
    r#"
:root {
  --bg-primary: hsl(220, 16%, 10%);
  --bg-card: hsl(220, 16%, 14%);
  --bg-card-sub: hsl(220, 16%, 18%);
  --border: hsl(220, 14%, 22%);
  --text-main: hsl(220, 14%, 96%);
  --text-muted: hsl(220, 10%, 65%);
  --accent-pass: hsl(150, 70%, 42%);
  --accent-fail: hsl(350, 80%, 55%);
  --accent-skip: hsl(45, 90%, 55%);
  --accent-primary: hsl(210, 90%, 58%);
  --font-sans: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", sans-serif;
  --font-mono: ui-monospace, SFMono-Regular, "SF Mono", Menlo, Consolas, monospace;
}

* { box-sizing: border-box; margin: 0; padding: 0; }
body {
  background-color: var(--bg-primary);
  color: var(--text-main);
  font-family: var(--font-sans);
  line-height: 1.5;
  padding: 24px;
}
.container { max-width: 1100px; margin: 0 auto; }

/* Header */
.header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding-bottom: 24px;
  border-bottom: 1px solid var(--border);
  margin-bottom: 24px;
}
.brand .logo {
  font-size: 24px;
  font-weight: 800;
  letter-spacing: -0.5px;
  color: var(--accent-primary);
}
.brand .version {
  font-size: 12px;
  color: var(--text-muted);
  margin-left: 6px;
}
.title-block h1 {
  font-size: 20px;
  font-weight: 600;
  display: flex;
  align-items: center;
  gap: 8px;
}
.title-block .timestamp {
  font-size: 13px;
  color: var(--text-muted);
  text-align: right;
}

/* Badges */
.badge {
  font-size: 12px;
  padding: 3px 8px;
  border-radius: 9999px;
  font-weight: 600;
  display: inline-block;
}
.badge-env { background: hsl(220, 20%, 25%); color: hsl(220, 10%, 85%); }
.badge-pass { background: rgba(34, 197, 94, 0.15); color: var(--accent-pass); }
.badge-fail { background: rgba(239, 68, 68, 0.15); color: var(--accent-fail); }

/* KPI Grid */
.summary-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
  gap: 16px;
  margin-bottom: 20px;
}
.kpi-card {
  background: var(--bg-card);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 16px 20px;
  display: flex;
  flex-direction: column;
}
.kpi-label { font-size: 13px; color: var(--text-muted); margin-bottom: 6px; }
.kpi-val { font-size: 28px; font-weight: 700; font-family: var(--font-mono); }
.status-pass { color: var(--accent-pass); }
.status-fail { color: var(--accent-fail); }

/* Progress Bar */
.progress-bar-wrap { margin-bottom: 24px; }
.progress-bar {
  display: flex;
  height: 8px;
  border-radius: 4px;
  overflow: hidden;
  background: hsl(220, 16%, 20%);
}
.bar-pass { background: var(--accent-pass); }
.bar-fail { background: var(--accent-fail); }
.bar-skip { background: var(--accent-skip); }

/* Toolbar */
.toolbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 16px;
}
.toolbar-title { font-size: 16px; font-weight: 600; }
.btn {
  background: var(--bg-card);
  color: var(--text-main);
  border: 1px solid var(--border);
  padding: 6px 12px;
  border-radius: 6px;
  font-size: 12px;
  cursor: pointer;
  transition: all 0.15s ease;
}
.btn:hover { background: var(--bg-card-sub); border-color: var(--text-muted); }
.btn-danger { color: var(--accent-fail); }

/* File & Request Cards */
.file-card {
  background: var(--bg-card);
  border: 1px solid var(--border);
  border-radius: 8px;
  margin-bottom: 20px;
  overflow: hidden;
}
.file-header {
  padding: 14px 18px;
  background: var(--bg-card-sub);
  display: flex;
  justify-content: space-between;
  align-items: center;
  border-bottom: 1px solid var(--border);
}
.file-title code { font-family: var(--font-mono); font-size: 14px; font-weight: 600; }
.file-meta { display: flex; align-items: center; gap: 12px; }
.file-meta .duration { font-size: 13px; color: var(--text-muted); font-family: var(--font-mono); }

/* Request Items */
.req-card {
  border-bottom: 1px solid var(--border);
}
.req-card:last-child { border-bottom: none; }
.req-summary {
  padding: 12px 18px;
  cursor: pointer;
  display: flex;
  justify-content: space-between;
  align-items: center;
  user-select: none;
}
.req-summary:hover { background: rgba(255, 255, 255, 0.02); }
.req-main { display: flex; align-items: center; gap: 10px; font-family: var(--font-mono); font-size: 13px; }
.method-tag {
  font-size: 11px;
  font-weight: 700;
  padding: 2px 6px;
  border-radius: 4px;
}
.m-get { background: rgba(59, 130, 246, 0.2); color: #60a5fa; }
.m-post { background: rgba(16, 185, 129, 0.2); color: #34d399; }
.m-put { background: rgba(245, 158, 11, 0.2); color: #fbbf24; }
.m-delete { background: rgba(239, 68, 68, 0.2); color: #f87171; }
.m-patch { background: rgba(168, 85, 247, 0.2); color: #c084fc; }
.m-other { background: rgba(156, 163, 175, 0.2); color: #9ca3af; }

.req-name {
  font-family: var(--font-sans);
  font-size: 12px;
  color: var(--text-muted);
  background: var(--bg-card-sub);
  padding: 1px 6px;
  border-radius: 4px;
}
.req-aside { display: flex; align-items: center; gap: 10px; font-family: var(--font-mono); font-size: 12px; }
.status-pill {
  padding: 2px 6px;
  border-radius: 4px;
  font-weight: 700;
  font-size: 11px;
}
.pill-ok { background: rgba(34, 197, 94, 0.2); color: var(--accent-pass); }
.pill-err { background: rgba(239, 68, 68, 0.2); color: var(--accent-fail); }
.pill-skip { background: rgba(234, 179, 8, 0.2); color: var(--accent-skip); }
.req-duration { color: var(--text-muted); }

/* Details Inner */
.req-detail {
  padding: 16px 20px;
  background: hsl(220, 16%, 12%);
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.sub-title {
  font-size: 12px;
  text-transform: uppercase;
  letter-spacing: 0.5px;
  color: var(--text-muted);
  margin-bottom: 8px;
  font-weight: 600;
}
.error-banner {
  background: rgba(239, 68, 68, 0.15);
  border: 1px solid rgba(239, 68, 68, 0.3);
  padding: 10px 14px;
  border-radius: 6px;
  font-size: 13px;
  color: #fca5a5;
}

/* Assertions */
.assertion-list { list-style: none; display: flex; flex-direction: column; gap: 6px; }
.assertion-list li {
  padding: 8px 12px;
  border-radius: 6px;
  background: var(--bg-card);
  border: 1px solid var(--border);
  font-size: 13px;
}
.assert-pass .assert-icon { color: var(--accent-pass); font-weight: 700; margin-right: 6px; }
.assert-fail .assert-icon { color: var(--accent-fail); font-weight: 700; margin-right: 6px; }
.assert-expr { font-family: var(--font-mono); }
.assert-msg { color: #fca5a5; font-size: 12px; margin-top: 4px; margin-left: 18px; }
.assert-evidence { margin-top: 6px; margin-left: 18px; display: flex; gap: 12px; font-size: 12px; }
.evidence-tag code { font-family: var(--font-mono); }
.evidence-tag.exp { color: #93c5fd; }
.evidence-tag.act { color: #fca5a5; }

/* Waterfall */
.waterfall-box {
  background: var(--bg-card);
  padding: 12px 16px;
  border-radius: 6px;
  border: 1px solid var(--border);
}
.waterfall-bar {
  display: flex;
  height: 10px;
  border-radius: 5px;
  overflow: hidden;
  background: hsl(220, 16%, 22%);
  margin-bottom: 10px;
}
.wf-seg { height: 100%; transition: opacity 0.2s; }
.wf-seg:hover { opacity: 0.8; }
.wf-dns { background: hsl(210, 80%, 60%); }
.wf-tcp { background: hsl(180, 70%, 50%); }
.wf-tls { background: hsl(270, 70%, 65%); }
.wf-ttfb { background: hsl(38, 90%, 55%); }
.wf-transfer { background: hsl(320, 70%, 60%); }

.wf-legend { display: flex; flex-wrap: wrap; gap: 14px; font-size: 12px; font-family: var(--font-mono); }
.legend-item { display: flex; align-items: center; gap: 6px; }
.dot { width: 8px; height: 8px; border-radius: 50%; display: inline-block; }

/* Code Snippet */
.code-snippet {
  background: hsl(220, 20%, 8%);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 10px;
  font-family: var(--font-mono);
  font-size: 12px;
  overflow-x: auto;
  color: hsl(220, 14%, 85%);
}

/* Footer */
.footer {
  text-align: center;
  padding-top: 24px;
  border-top: 1px solid var(--border);
  font-size: 12px;
  color: var(--text-muted);
}
.footer a { color: var(--accent-primary); text-decoration: none; }
.footer a:hover { text-decoration: underline; }
"#
}
