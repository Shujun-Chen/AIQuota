// AIQuota panel UI. Pure rendering: data comes from GET /api/quota (output of the
// Rust aiquota-cli), refresh state from GET /api/meta. The window itself is a
// WKWebView hosted by the Go menu bar app.

interface QuotaWindow {
  id: string;
  label: string;
  remaining: number;
  resetsAt: string | null;
  resetText: string;
  displayText: string | null;
}

interface Provider {
  id: string;
  name: string;
  remaining: number | null;
  amountText: string | null;
  subtitle: string;
  detailLines: string[];
  error: string | null;
  windows: QuotaWindow[];
}

interface QuotaDoc { generatedAt: string; providers: Provider[] }

interface Meta { refreshing: boolean; lastError: string; hasData: boolean; fetchedAt: string }

const app = document.getElementById('app') as HTMLElement;
let refreshing = false;
let meta: Meta = { refreshing: false, lastError: '', hasData: false, fetchedAt: '' };

const GREEN = '#04B54B';
const YELLOW = '#F5A623';
const RED = '#F73646';

function esc(v: unknown): string {
  return String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c] as string));
}

function colorFor(remaining: number): string {
  if (remaining >= 60) return GREEN;
  if (remaining >= 25) return YELLOW;
  return RED;
}

function percentText(v: number): string {
  if (v === Math.round(v)) return `${Math.round(v)}%`;
  return `${v.toFixed(1)}%`;
}

function clockText(d: Date): string {
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

function headline(): string {
  if (meta.refreshing && !meta.hasData) return '正在连接各服务…';
  if (!meta.fetchedAt) return '尚未刷新';
  const d = new Date(meta.fetchedAt);
  if (Number.isNaN(d.getTime())) return '尚未刷新';
  return `更新于 ${clockText(d)}`;
}

function renderWindow(w: QuotaWindow): string {
  const pct = Math.max(0, Math.min(100, w.remaining));
  const hasAmount = !!w.displayText;
  const value = hasAmount ? w.displayText as string : percentText(w.remaining);
  return `
    <div class="win">
      <div class="meta">
        <span class="lbl">${esc(w.label)}</span>
        <span><span class="pct">${esc(value)}</span> <span class="lbl">${esc(w.resetText)}</span></span>
      </div>
      ${hasAmount ? '' : `<div class="bar"><i style="width:${pct}%;background:${colorFor(w.remaining)}"></i></div>`}
    </div>`;
}

function renderProvider(p: Provider): string {
  const winHtml = (p.windows || []).map(renderWindow).join('');
  const details = (p.detailLines || []).map((l) => `<div class="detail">${esc(l)}</div>`).join('');
  const error = p.error ? `<div class="err">${esc(p.error)}</div>` : '';
  const amount = p.amountText ? `<div class="amount">${esc(p.amountText)}</div>` : '';
  return `
    <section class="card">
      <div class="row">
        <span class="name">${esc(p.name)}</span>
        ${p.remaining !== null && p.remaining !== undefined ? `<span class="pct" style="color:${colorFor(p.remaining)}">${percentText(p.remaining)}</span>` : ''}
      </div>
      ${amount}
      ${p.subtitle ? `<div class="sub">${esc(p.subtitle)}</div>` : ''}
      ${winHtml}
      ${details}
      ${error}
    </section>`;
}

function render(doc: QuotaDoc | null): void {
  const providers = doc?.providers || [];
  const values = providers.map((p) => p.remaining).filter((v): v is number => v !== null && v !== undefined);
  let overall = '';
  if (values.length) {
    const lowest = Math.min(...values);
    overall = `
      <section class="card">
        <div class="overall">
          <span class="num" style="color:${colorFor(lowest)}">${percentText(lowest)}</span>
          <div class="rest">
            <div class="name">整体余量</div>
            <div class="sub">取各家最低额度窗口</div>
          </div>
        </div>
      </section>`;
  }
  const banner = meta.lastError ? `<div class="banner">刷新失败：${esc(meta.lastError)}（显示上次结果）</div>` : '';
  app.innerHTML = `
    <header>
      <h1>AIQuota</h1>
      <span class="headline">${esc(headline())}</span>
      <button id="refresh" ${refreshing ? 'disabled' : ''}>${refreshing ? '刷新中…' : '刷新'}</button>
      <button id="quit">退出</button>
    </header>
    ${banner}
    ${overall}
    ${providers.map(renderProvider).join('')}
    ${providers.length === 0 ? '<p class="loading">正在连接各服务…</p>' : ''}
  `;
  document.getElementById('refresh')?.addEventListener('click', () => void triggerRefresh());
  document.getElementById('quit')?.addEventListener('click', () => void quitApp());
}

async function loadQuota(): Promise<QuotaDoc | null> {
  try {
    const res = await fetch('/api/quota', { cache: 'no-store' });
    if (!res.ok) return null;
    return (await res.json()) as QuotaDoc;
  } catch {
    return null;
  }
}

async function loadMeta(): Promise<void> {
  try {
    const res = await fetch('/api/meta', { cache: 'no-store' });
    if (res.ok) meta = (await res.json()) as Meta;
  } catch { /* keep previous meta */ }
}

async function triggerRefresh(): Promise<void> {
  refreshing = true;
  render(await loadQuota());
  try {
    await fetch('/api/refresh', { method: 'POST' });
  } catch { /* ignore */ }
  await waitForIdle();
}

async function waitForIdle(): Promise<void> {
  for (let i = 0; i < 120; i++) {
    await new Promise((r) => window.setTimeout(r, 1000));
    await loadMeta();
    if (!meta.refreshing) break;
  }
  refreshing = false;
  render(await loadQuota());
}

async function quitApp(): Promise<void> {
  try {
    await fetch('/api/quit', { method: 'POST' });
  } catch { /* process exits */ }
}

async function boot(): Promise<void> {
  await loadMeta();
  refreshing = meta.refreshing;
  render(await loadQuota());
  // Opening the panel refreshes immediately (same behaviour as the SwiftUI panel).
  void fetch('/api/refresh', { method: 'POST' }).catch(() => undefined);
  await waitForIdle();
  window.setInterval(async () => {
    if (document.hidden) return;
    await loadMeta();
    render(await loadQuota());
  }, 60000);
}

void boot();
