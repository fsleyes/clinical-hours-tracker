// Entry point: the main window (sidebar + pages) or, at #quick, the tray's Quick Log panel.
import { html, render, useState, useEffect, useErrorBoundary } from './vendor/preact-htm.js';
import { call, invoke, on, errText, inTauri } from './api.js';
import * as Day from './day.js';
import {
  S, set, useStore, boot, reload, refreshStatus, navigate, SECTIONS, SHEETS, openSheet, closeSheet, checkRecap, showRecap,
  toConfirmCount, normalizeActivity, undoToast, CATS, CAT_COLOR, openClients, openGroups, ask,
} from './store.js';
import { Icon, HoursTicker, ToastHost, MenuHost, ConfirmHost, AlertHost } from './components.js';
import { EntryForm } from './entryform.js';
import { LogPage, logToolbar, logSubtitle, logDraft } from './pages/log.js';
import { SessionsPage, sessionsToolbar, sessionsSubtitle } from './pages/sessions.js';
import { ClientsPage, clientsToolbar, clientsSubtitle } from './pages/clients.js';
import { SupervisorsPage, supervisorsToolbar, supervisorsSubtitle } from './pages/supervisors.js';
import { CalendarPage, calendarToolbar, calendarSubtitle } from './pages/calendar.js';
import { RecurringPage, recurringToolbar, recurringSubtitle } from './pages/recurring.js';
import { SummaryPage, summaryToolbar, summarySubtitle, exportExcel } from './pages/summary.js';
import { SetupPage, setupSubtitle } from './pages/setup.js';
import './pages/batch.js';
import './pages/recap.js';

const QUICK = location.hash === '#quick';

const PAGES = {
  log: { Page: LogPage, toolbar: logToolbar, sub: logSubtitle },
  sessions: { Page: SessionsPage, toolbar: sessionsToolbar, sub: sessionsSubtitle, fill: true },
  clients: { Page: ClientsPage, toolbar: clientsToolbar, sub: clientsSubtitle, fill: true },
  supervisors: { Page: SupervisorsPage, toolbar: supervisorsToolbar, sub: supervisorsSubtitle, fill: true },
  calendar: { Page: CalendarPage, toolbar: calendarToolbar, sub: calendarSubtitle },
  recurring: { Page: RecurringPage, toolbar: recurringToolbar, sub: recurringSubtitle, fill: true },
  summary: { Page: SummaryPage, toolbar: summaryToolbar, sub: summarySubtitle },
  setup: { Page: SetupPage, sub: setupSubtitle },
};

// ---------- sidebar ----------
function NavRow({ item, badge }) {
  const on = S.section === item.id;
  return html`<button class=${'nav' + (on ? ' on' : '')} onClick=${() => navigate(item.id)} aria-current=${on ? 'page' : null}>
    ${Icon(item.icon)}<span>${item.title}</span>${badge > 0 ? html`<span class="badge">${badge}</span>` : null}</button>`;
}

function Sidebar() {
  const d = S.data;
  const sec = id => SECTIONS.find(s => s.id === id);
  return html`<aside class="sidebar">
    <div class="brand"><img src="img/logo.svg" alt=""/>Clinical Hours Tracker</div>
    <h6>Track</h6>
    <${NavRow} item=${sec('log')} badge=${toConfirmCount()}/>
    <${NavRow} item=${sec('sessions')}/>
    <${NavRow} item=${sec('clients')} badge=${openClients().length + openGroups().length}/>
    <${NavRow} item=${sec('supervisors')}/>
    <${NavRow} item=${sec('calendar')}/>
    <${NavRow} item=${sec('recurring')}/>
    <h6>Report</h6>
    <${NavRow} item=${sec('summary')}/>
    <h6>App</h6>
    <${NavRow} item=${sec('setup')}/>
    <div class="side-totals col" style="gap:6px">
      <span class="lbl">DIRECT CONTACT</span>
      <${HoursTicker} minutes=${d.directMinutes} size=${22}/>
      <span class="small muted"><span class="num">${Day.hrs(d.totalMinutes)}</span> h total logged</span>
    </div>
  </aside>`;
}

function Shell() {
  const p = PAGES[S.section] || PAGES.log;
  const title = (SECTIONS.find(s => s.id === S.section) || SECTIONS[0]).title;
  return html`<div class="shell" inert=${!!S.sheet || !!S.confirm || !!S.alert}>
    <${Sidebar}/>
    <main class="main">
      <div class="topbar"><div class="col" style="gap:0"><h1>${title}</h1>${p.sub ? html`<span class="sub">${p.sub()}</span>` : null}</div>
        <span class="spacer"></span>${p.toolbar ? p.toolbar() : null}</div>
      <div class=${'page' + (p.fill ? ' fill' : '')} key=${S.section}><${p.Page}/></div>
    </main>
  </div>`;
}

// ---------- data folder missing ----------
function MissingData() {
  const st = S.status;
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);
  async function attempt(fn) {
    setBusy(true); setError(null);
    try { await fn(); await boot(); } catch (e) { setError(errText(e)); await refreshStatus(); }
    setBusy(false);
  }
  async function locate() {
    const p = await call('pickFolder', { title: 'Find the folder that holds your Clinical Hours Tracker data (tracker.db)' });
    if (p) await attempt(() => call('chooseDataFolder', { path: p, existing: true }));
  }
  function fresh() {
    ask('Start with an empty tracker?',
      `This creates a new, empty database in ${st.dataDir}. Only do this if you've never used Clinical Hours Tracker with this folder — your old sessions won't be in it.\n\nIf your data is in another folder or on a drive that isn't connected, use Find My Data instead.`,
      [{ label: 'Start Empty', role: 'destructive', action: () => attempt(() => call('startFreshHere')) }, { label: 'Cancel', role: 'cancel' }]);
  }
  return html`<div class="welcome">
    <span style="color:var(--orange)">${Icon('folder', 'big')}</span>
    <div class="col" style="align-items:center;gap:8px;max-width:560px;text-align:center"><h1>Can't find your data</h1>
      <span class="muted" style="font-size:15px">Clinical Hours Tracker keeps its data in the folder below, but the database isn't there.
        If you moved or renamed the folder, or it's on a drive or cloud folder that isn't available right now,
        reconnect it and click <b>Try Again</b>, or use <b>Find My Data</b> to point to its new location.</span></div>
    <div class="pathbox" style="width:560px"><span style="color:var(--orange)">${Icon('folder')}</span><span class="grow ellipsis selectable" title=${st.dataDir}>${st.dataDir}</span></div>
    ${error ? html`<span class="small" style="color:var(--red);max-width:560px">${error}</span>` : null}
    <div class="row" style="gap:10px">
      <button class="btn lg" disabled=${busy} onClick=${() => attempt(() => call('retryOpen'))}>Try Again</button>
      <button class="btn primary lg" disabled=${busy} data-default onClick=${locate}>Find My Data…</button>
    </div>
    <button class="btn link small" disabled=${busy} onClick=${fresh}>Start with an empty tracker instead…</button>
    ${st.envOverride ? html`<span class="small muted">Using the APPIC_TRACKER_DATA folder from the environment.</span>` : null}
  </div>`;
}

// ---------- first run ----------
function Welcome() {
  const st = S.status;
  if (st.missingDb) return html`<${MissingData}/>`;
  const [path, setPath] = useState(st.dataDir || st.defaultDataDir);
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);
  const feature = (icon, color, title, text) => html`<div class="feature"><span style=${`color:${color}`}>${Icon(icon)}</span>
    <div class="col" style="gap:2px"><span class="bold">${title}</span><span class="muted">${text}</span></div></div>`;
  async function choose() {
    try {
      const p = await call('pickFolder', { title: 'Choose a folder for your Clinical Hours Tracker data' });
      if (p) { setPath(p); setError(null); }
    } catch (e) { setError(errText(e)); }
  }

async function start() {
    setBusy(true);
    try { await call('chooseDataFolder', { path }); await boot(); } catch (e) { setError(errText(e)); await refreshStatus(); }
    setBusy(false);
  }
  return html`<div class="welcome">
    <img src="img/logo.svg" width="96" height="96" alt=""/>
    <div class="col" style="align-items:center;gap:8px"><h1>Welcome to Clinical Hours Tracker</h1>
      <span class="muted" style="font-size:16px">Log practicum hours in seconds. Get AAPI-ready totals any time.</span></div>
    <div class="col" style="width:460px;gap:14px">
      ${feature('bolt', 'var(--yellow)', 'Fast logging', 'Pick a client, tap a duration, press Enter.')}
      ${feature('recurring', 'var(--blue)', 'Recurring sessions', 'Confirm your weekly clients with one click.')}
      ${feature('chart', 'var(--purple)', 'AAPI summary & Excel export', 'Every category, as of any date.')}
      ${feature('lock', 'var(--green)', 'Private by design', 'Your data stays in a folder you choose — never inside the app.')}
    </div>
    <div class="col" style="width:460px;gap:8px">
      <span class="bold" style="font-size:14px">Where should your data live?</span>
      <div class="pathbox"><span style="color:var(--blue)">${Icon('folder')}</span><span class="grow ellipsis selectable" title=${path}>${path}</span>
        <button class="btn" onClick=${choose}>Choose…</button></div>
      <span class="small muted">Holds the database, daily backups and exports. Use pseudonyms only — no names or birthdates.</span>
      ${error ? html`<span class="small" style="color:var(--red)">${error}</span>` : null}
      ${st.openError ? html`<span class="small" style="color:var(--red)">${st.openError}</span>` : null}
    </div>
    <button class="btn primary lg" style="width:220px" disabled=${busy} data-default onClick=${start}>Get Started</button>
  </div>`;
}

// ---------- tray quick log ----------
function Quick() {
  const ready = S.status && S.status.ready && S.data;
  const n = ready ? toConfirmCount() : 0;
  const d = S.quickDraft;
  return html`<div class="quick">
    <div class="row"><img src="img/logo.svg" width="26" height="26" alt=""/><span class="bold" style="font-size:15px">Quick Log</span><span class="spacer"></span>
      ${ready ? html`<span class="small"><${HoursTicker} minutes=${S.data.totalMinutes} size=${13} suffix="h logged"/></span>` : null}</div>
    ${!ready ? html`<span class="muted">Open the tracker to finish setup.</span>` : [
      n > 0 ? html`<button key="tc" class="banner" style="border:none;cursor:default;text-align:left" onClick=${() => invoke('show_main_cmd', { section: 'log' })}>
          ${Icon('recurring')}<span>${Day.plural(n, 'session')} to confirm</span><span class="spacer"></span><span class="faint">${Icon('right')}</span></button>` : null,
      html`<${EntryForm} key="f" draft=${d} onChange=${x => set({ quickDraft: x })} mode="quick"/>`,
      html`<button key="b" class="btn primary lg" style=${`--tint:${CAT_COLOR[d.category]};width:100%`} disabled=${!S.data.sites.length || S.logging}
          onClick=${() => logDraft('quickDraft')}>${Icon('check')}Log Session</button>`,
      S.toast ? html`<div key="t" class="row small"><span style="color:var(--green)">${Icon('checkCircle')}</span><span class="grow">${S.toast.message}</span>
          ${S.toast.deleteIds.length || S.toast.restore.length ? html`<button class="btn sm" onClick=${undoToast}>Undo</button>` : null}</div>` : null,
    ]}
    <hr class="divider"/>
    <div class="row"><button class="btn link" onClick=${() => invoke('show_main_cmd', {})}>${Icon('window')}Open Tracker</button><span class="spacer"></span>
      <button class="btn link" onClick=${() => invoke('quit')}>${Icon('quit')}Quit</button></div>
  </div>`;
}

// ---------- root ----------
function SheetHost() {
  const sh = S.sheet;
  if (!sh) return null;
  const C = SHEETS[sh.type];
  return C ? html`<${C} key=${sh.key} ...${sh.props}/>` : null;
}

/** If a page fails to draw, say so (with a way back) instead of leaving a blank window. */
function Root() {
  const [err, reset] = useErrorBoundary();
  if (err) return html`<div class="welcome"><h1>Something went wrong</h1>
    <span class="muted selectable" style="white-space:pre-wrap;max-width:640px">${errText(err)}</span>
    <button class="btn primary lg" onClick=${() => { navigate('log'); reset(); }}>Back to Log</button></div>`;
  return html`<${App}/>`;
}

function App() {
  useStore();
  if (!S.status) return html`<div class="welcome"><span class="muted selectable" style="white-space:pre-wrap;max-width:600px">${
    S.alert ? `Clinical Hours Tracker couldn't start:\n${S.alert}` : inTauri ? 'Loading…' : 'Clinical Hours Tracker has to run inside the app window.'}</span></div>`;
  if (QUICK) return html`<${Quick}/>`;
  if (!S.status.ready || !S.data) return [html`<${Welcome} key="w"/>`, html`<${ConfirmHost} key="c"/>`];
  return html`<${Shell}/><${SheetHost}/><${ToastHost}/><${ConfirmHost}/><${AlertHost}/><${MenuHost}/>`;
}

// ---------- keyboard ----------
function onKey(ev) {
  const mod = ev.metaKey || ev.ctrlKey;
  const tag = ev.target && ev.target.tagName;
  if (ev.key === 'Escape') {
    if (S.menu) return set({ menu: null });
    if (S.alert) return set({ alert: null });
    if (S.confirm) return set({ confirm: null });
    if (S.sheet) { ev.preventDefault(); return closeSheet(); }
    if (QUICK) return invoke('hide_quick');
    return;
  }
  if (ev.key === 'Enter' && !mod && !ev.shiftKey && !ev.altKey && !ev.isComposing && !ev.defaultPrevented) {
    if (tag === 'TEXTAREA' || tag === 'BUTTON' || tag === 'SELECT' || S.menu || S.alert || S.confirm) return;
    if (ev.target.closest && ev.target.closest('.table-wrap')) return;
    const scope = S.sheet ? document.querySelector('.sheet') : document;
    const btn = scope && scope.querySelector('[data-default]:not(:disabled)');
    if (btn) { ev.preventDefault(); btn.click(); return; }
    if (QUICK && S.data) { ev.preventDefault(); logDraft('quickDraft'); return; }
    if (!S.sheet && S.data && S.section === 'log') { ev.preventDefault(); logDraft(); }
    return;
  }
  if (QUICK || !mod || !S.data || S.sheet) return;
  const digit = /^Digit([1-9])$/.exec(ev.code);
  if (digit && ev.altKey && !ev.shiftKey) {
    const c = CATS[+digit[1] - 1];
    if (c) { ev.preventDefault(); navigate('log'); set({ logDraft: normalizeActivity({ ...S.logDraft, category: c }) }); }
    return;
  }
  if (digit && !ev.altKey && !ev.shiftKey) {
    const s = SECTIONS[+digit[1] - 1];
    if (s) { ev.preventDefault(); navigate(s.id); }
    return;
  }
  const k = ev.key.toLowerCase();
  if (ev.shiftKey && k === 'n') { ev.preventDefault(); openSheet('batchSessions', { who: S.logDraft.who }); }
  else if (ev.shiftKey && k === 'k') { ev.preventDefault(); navigate('clients'); openSheet('client', {}); }
  else if (ev.shiftKey && k === 'r') { ev.preventDefault(); showRecap(); }
  else if (!ev.shiftKey && k === 'e') { ev.preventDefault(); navigate('summary'); exportExcel(); }
}

// Windows 11 draws the window on Mica; earlier Windows keeps the opaque background.
async function detectMica() {
  if (!S.status || S.status.platform !== 'windows' || QUICK) return;
  try {
    const v = await navigator.userAgentData.getHighEntropyValues(['platformVersion']);
    if (parseInt(v.platformVersion, 10) >= 13) document.body.classList.add('mica');
  } catch { /* older WebView2 — stay opaque */ }
}

window.addEventListener('error', ev => {
  if (/ResizeObserver loop/.test(ev.message || '')) return;   // a harmless layout notice, not a failure
  set({ alert: `${ev.message} (${(ev.filename || '').split('/').pop()}:${ev.lineno})` });
});
window.addEventListener('unhandledrejection', ev => set({ alert: errText(ev.reason) }));

async function start() {
  if (QUICK) document.body.classList.add('quickwin');
  render(html`<${Root}/>`, document.getElementById("app"));
  window.addEventListener('keydown', onKey);
  // stop the webview's own menu (Back / Reload / Inspect) — the app shows its own where it has one
  window.addEventListener('contextmenu', ev => { if (!ev.target.closest('input,textarea')) ev.preventDefault(); });
  try { await boot(); } catch (e) { set({ alert: errText(e) }); }
  detectMica();
  on('changed', async method => {
    if (method === 'setAppearance') { await refreshStatus(); return; }   // nothing else changed
    if (!S.status || !S.status.ready) await refreshStatus();
    if (S.status && S.status.ready) await reload();
  });
  on('navigate', sec => navigate(sec));
  // the app can sit in the tray for days: when the date changes, refresh "today" (dates, To Confirm, this week)
  let day = Day.today();
  setInterval(() => { if (Day.today() !== day) { day = Day.today(); if (S.status && S.status.ready) reload(); } }, 60 * 1000);
  on('quick-shown', async () => { await refreshStatus(); if (S.status.ready) await reload(); else set({ data: null }); });
  if (!QUICK) {
    checkRecap();
    window.addEventListener('focus', async () => {
      if (!S.status || !S.status.ready) return;
      await reload();       // a new day may have started while the app sat in the tray
      checkRecap();
    });
  }
}

start();
