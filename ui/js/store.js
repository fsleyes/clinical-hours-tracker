// App state and actions — the web port of the Mac app's AppModel.
import { useLayoutEffect, useReducer } from './vendor/preact-htm.js';
import { call, errText } from './api.js';
import * as Day from './day.js';

export const SECTIONS = [
  { id: 'log', title: 'Log', icon: 'log' },
  { id: 'sessions', title: 'Sessions', icon: 'sessions' },
  { id: 'clients', title: 'Clients', icon: 'clients' },
  { id: 'supervisors', title: 'Supervisors', icon: 'supervisors' },
  { id: 'calendar', title: 'Calendar', icon: 'calendar' },
  { id: 'recurring', title: 'Recurring', icon: 'recurring' },
  { id: 'summary', title: 'AAPI Summary', icon: 'summary' },
  { id: 'setup', title: 'Setup', icon: 'setup' },
];

export const CATS = ['intervention', 'assessment', 'supervision', 'support'];
export const CAT_LABEL = { intervention: 'Intervention', assessment: 'Assessment', supervision: 'Supervision', support: 'Support' };
/** Category colors are CSS variables, so a custom color (Setup → Appearance) shows up everywhere at once. */
export const CAT_COLOR = { intervention: 'var(--cat-intervention)', assessment: 'var(--cat-assessment)', supervision: 'var(--cat-supervision)', support: 'var(--cat-support)' };
/** Ready-made category palettes. "Default" stores no colors, so the built-in ones adjust for light and dark mode. */
export const COLOR_PRESETS = [
  { id: 'default', name: 'Default', colors: {} },
  { id: 'colorblind', name: 'Colorblind-safe', colors: { intervention: '#0072b2', assessment: '#cc79a7', supervision: '#e69f00', support: '#009e73' } },
  { id: 'vivid', name: 'Vivid', colors: { intervention: '#0070f3', assessment: '#c026d3', supervision: '#f97316', support: '#10b981' } },
  { id: 'jewel', name: 'Jewel', colors: { intervention: '#1e40af', assessment: '#7e22ce', supervision: '#b45309', support: '#047857' } },
  { id: 'earth', name: 'Earth', colors: { intervention: '#3d6b8c', assessment: '#8c4f6b', supervision: '#b5652a', support: '#5f8a3a' } },
  { id: 'muted', name: 'Muted', colors: { intervention: '#5b7db1', assessment: '#9b6fb0', supervision: '#c98a4b', support: '#4f9a94' } },
];

/** Put the saved theme and category colors on the page. Runs in every window (main and Quick Log). */
export function applyAppearance(a) {
  const root = document.documentElement;
  const theme = (a && a.theme) || 'system';
  if (theme === 'system') delete root.dataset.theme; else root.dataset.theme = theme;
  for (const c of CATS) {
    const hex = a && a.colors && a.colors[c];
    if (hex) root.style.setProperty(`--cat-${c}`, hex); else root.style.removeProperty(`--cat-${c}`);
  }
}

/** A CSS color as "#rrggbb", as it currently renders (so a built-in color reflects light / dark mode). */
export function resolvedHex(cssColor) {
  const probe = document.createElement('span');
  probe.style.color = cssColor;
  probe.style.display = 'none';
  document.body.appendChild(probe);
  const rgb = getComputedStyle(probe).color;
  probe.remove();
  const m = rgb.match(/[\d.]+/g);
  if (!m || m.length < 3) return '#000000';
  return '#' + m.slice(0, 3).map(x => Math.round(+x).toString(16).padStart(2, '0')).join('');
}
export const PRESETS = [[30, '30m'], [45, '45m'], [50, '50m'], [60, '1h'], [90, '1.5h'], [120, '2h'], [180, '3h']];
export const shortModality = m => ({ 'Telehealth (video)': 'Video', Telephone: 'Phone' })[m] || m;
export const modalityIcon = m => ({ 'Telehealth (video)': 'video', Telephone: 'phone' })[m] || 'person';

// ---- store ----
const listeners = new Set();
export const S = {
  status: null, vocab: null, data: null, revision: 0,
  section: localStorage.getItem('section') || 'log',
  toast: null, alert: null, sheet: null, menu: null, confirm: null, logging: false,
  logDraft: newDraft(), quickDraft: newDraft(),
  clientSelection: null,
};
let version = 0;
export function set(patch) { Object.assign(S, patch); version++; listeners.forEach(f => f()); }
/** Re-render on any store change. Subscribes in a layout effect (runs right after render): a plain
 *  effect waits for an animation frame, which a window sitting in the tray never gets. */
export function useStore() {
  const [, force] = useReducer(x => x + 1, 0);
  const seen = version;
  useLayoutEffect(() => {
    listeners.add(force);
    if (version !== seen) force();          // a change landed between render and subscribe
    return () => listeners.delete(force);
  }, []);
  return S;
}

export function newDraft() {
  return {
    // dateFor = the "today" the date defaulted to; while date still equals it, the date follows the calendar
    category: 'intervention', date: Day.today(), dateFor: Day.today(), who: null, supervisorId: null, activity: 'Individual Therapy',
    siteId: null, minutes: 60, modality: 'In person', purpose: 'Clinical', instrumentIds: [], specify: '', note: '',
    weekday: Day.weekday(Day.today()), time: '09:00', startDate: Day.today(),
  };
}

export function draftFromEntry(e, instrumentIds) {
  return {
    ...newDraft(), category: e.category, date: e.date,
    who: e.clientId != null ? { kind: 'client', id: e.clientId } : e.groupId != null ? { kind: 'group', id: e.groupId } : null,
    supervisorId: e.supervisorId, activity: e.activity, siteId: e.siteId, minutes: e.minutes, modality: e.modality,
    purpose: e.purpose || 'Clinical', instrumentIds: [...instrumentIds], specify: e.specify || '', note: e.note || '',
  };
}

/** The EntryInput the core expects. */
export function draftInput(d, o = {}) {
  const usesWho = d.category !== 'supervision';
  const who = usesWho ? d.who : null;
  const note = o.note !== undefined ? o.note : (d.note ? d.note : null);
  return {
    date: o.date || d.date, siteId: d.siteId, category: d.category, activity: d.activity,
    minutes: o.minutes || d.minutes, modality: d.modality,
    clientId: who && who.kind === 'client' ? who.id : null, groupId: who && who.kind === 'group' ? who.id : null,
    supervisorId: d.category === 'supervision' ? d.supervisorId : null,
    purpose: d.category === 'assessment' ? d.purpose : null,
    specify: d.specify ? d.specify : null, note,
    instrumentIds: d.category === 'assessment' ? [...d.instrumentIds] : [],
  };
}

export const sameWho = (a, b) => (!a && !b) || (a && b && a.kind === b.kind && a.id === b.id);
export const whoKey = w => (w ? `${w.kind[0]}${w.id}` : '-');

// ---- lifecycle ----
export async function boot() {
  const [status, vocab] = await Promise.all([call('status'), call('vocab')]);
  applyAppearance(status.appearance);
  set({ status, vocab });
  if (status.ready) await reload();
}

export async function refreshStatus() {
  const status = await call('status');
  applyAppearance(status.appearance);
  set({ status });
}

/** After midnight, move the Log and Quick Log dates to today — unless you picked a date yourself. */
export function rollDraftDates() {
  const today = Day.today();
  const patch = {};
  for (const k of ['logDraft', 'quickDraft']) {
    const d = S[k];
    if (d && d.dateFor !== today && d.date === d.dateFor) patch[k] = { ...d, date: today, dateFor: today };
  }
  if (Object.keys(patch).length) set(patch);
}

export async function reload() {
  rollDraftDates();
  try {
    const data = await call('load');
    const first = activeSites(data)[0];
    const patch = { data, revision: S.revision + 1 };
    if (S.logDraft.siteId == null && first) patch.logDraft = { ...S.logDraft, siteId: first.id };
    if (S.quickDraft.siteId == null && first) patch.quickDraft = { ...S.quickDraft, siteId: first.id };
    set(patch);
    // a group's type may have changed, and with it the activity its sessions use
    for (const key of ['logDraft', 'quickDraft']) {
      const d = S[key];
      if (d.who && d.who.kind === 'group') {
        const x = normalizeActivity(d);
        if (x !== d) set({ [key]: x });
      }
    }
  } catch (e) { set({ alert: errText(e) }); }
}

/** Run a write; show any error; reload. Returns the result, or undefined on failure. */
export async function run(method, args = {}) {
  try {
    const v = await call(method, args);
    await reload();
    return v === null ? true : v;
  } catch (e) {
    set({ alert: errText(e) });
    await reload();
    return undefined;
  }
}

export function navigate(section) {
  localStorage.setItem('section', section);
  set({ section, menu: null });
}

// ---- lookups ----
export const activeSites = d => (d ? d.sites.filter(s => s.active) : []);
export const isClosedC = c => c.closedOn != null;
export function client(id) { return id == null || !S.data ? null : S.data.clients.find(c => c.id === id) || null; }
export function group(id) { return id == null || !S.data ? null : S.data.groups.find(g => g.id === id) || null; }
/** The people in a group, family or couple (not clients of their own). */
export const membersOf = groupId => (S.data ? S.data.members.filter(m => m.groupId === groupId) : []);
export function site(id) { return id == null || !S.data ? null : S.data.sites.find(s => s.id === id) || null; }
export function label(who) {
  if (!who) return 'No client';
  const x = who.kind === 'client' ? client(who.id) : group(who.id);
  return x ? (x.code || x.name) : '?';
}
export function isClosed(who) {
  if (!who) return false;
  const x = who.kind === 'client' ? client(who.id) : group(who.id);
  return x ? x.closedOn != null : false;
}
export const openClients = () => (S.data ? S.data.clients.filter(c => c.closedOn == null) : []);
export const openGroups = () => (S.data ? S.data.groups.filter(g => g.closedOn == null) : []);
export const activeSupervisors = () => (S.data ? S.data.supervisors.filter(s => s.active) : []);
export const activeInstruments = () => (S.data ? S.data.instruments.filter(i => i.active) : []);
/** Open clients/groups, most recently seen first. */
export function recentOpen(n = 6) {
  return (S.data ? S.data.recentWho : []).filter(w => !isClosed(w) && label(w) !== '?').slice(0, n);
}

// ---- semesters (same rules as the core's SemesterIndex) ----
export function semesterFor(e, sems = S.data ? S.data.semesters : []) {
  const list = [...sems].sort((a, b) => (a.start < b.start ? -1 : 1));
  const eff = s => (s.supervisorId != null ? s.supervisorId : s.autoSupervisorId);
  let i = -1;
  list.forEach((s, k) => { if (s.start <= e.date) i = k; });
  if (i < 0) {
    if (e.category === 'supervision' && e.supervisorId != null && list[0] && eff(list[0]) === e.supervisorId) return list[0];
    return null;
  }
  if (e.category !== 'supervision' || e.supervisorId == null) return list[i];
  const own = eff(list[i]);
  if (own == null || own === e.supervisorId) return list[i];
  if (i > 0 && eff(list[i - 1]) === e.supervisorId) return list[i - 1];
  if (i + 1 < list.length && eff(list[i + 1]) === e.supervisorId) return list[i + 1];
  return list[i];
}
export function semesterContaining(date) {
  const list = S.data ? [...S.data.semesters].sort((a, b) => (a.start < b.start ? -1 : 1)) : [];
  let hit = null;
  list.forEach(s => { if (s.start <= date) hit = s; });
  return hit;
}
export const semContains = (s, d) => d >= s.start && (s.end == null || d <= s.end);

// ---- entry-form logic ----
export function activitiesFor(d) {
  const V = S.vocab;
  if (!V) return [];
  const all = V.activities[d.category] || [];
  if (d.category !== 'intervention') return all;
  const map = V.groupServiceToGroupType;
  if (d.who && d.who.kind === 'group') {
    const g = group(d.who.id);
    if (g) return Object.keys(map).filter(k => map[k] === g.groupType);
  }
  return all.filter(a => !(a in map));
}

export function normalizeActivity(d) {
  const opts = activitiesFor(d);
  return opts.includes(d.activity) ? d : { ...d, activity: opts[0] || '' };
}

/** Picking a client fills the site, and the activity/duration/modality used last time. */
export async function applyWhoDefaults(d) {
  if (!d.who) return normalizeActivity(d);
  let x = { ...d };
  const c = d.who.kind === 'client' ? client(d.who.id) : group(d.who.id);
  if (c) x.siteId = c.siteId;
  let last = null;
  try {
    last = await call('lastEntry', d.who.kind === 'client' ? { clientId: d.who.id } : { groupId: d.who.id });
  } catch { /* none */ }
  if (last) {
    const direct = ['intervention', 'assessment'];
    if (direct.includes(x.category) && direct.includes(last.category) && last.category !== x.category) x.category = last.category;
    if (last.category === x.category) {
      x.activity = last.activity; x.minutes = last.minutes; x.modality = last.modality; x.siteId = last.siteId;
      if (last.category === 'assessment' && last.purpose) x.purpose = last.purpose;
    }
  }
  return normalizeActivity(x);
}

export async function applySupervisorDefaults(d) {
  if (d.supervisorId == null) return d;
  let x = { ...d };
  let last = null;
  try { last = await call('lastEntry', { supervisorId: d.supervisorId }); } catch { /* none */ }
  if (last) { x.activity = last.activity; x.minutes = last.minutes; x.siteId = last.siteId; x.modality = last.modality; }
  else {
    const s = S.data.supervisors.find(v => v.id === d.supervisorId);
    if (s && s.siteId != null) x.siteId = s.siteId;
  }
  return normalizeActivity(x);
}

// ---- actions ----
let toastTimer = null;
export function showToast(message, undo = {}) {
  const t = { id: Math.random(), message, deleteIds: undo.deleteIds || [], restore: undo.restore || [] };
  set({ toast: t });
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { if (S.toast && S.toast.id === t.id) set({ toast: null }); }, 15000);
}

export async function undoToast() {
  const t = S.toast;
  if (!t) return;
  set({ toast: null });
  await run('undo', { deleteIds: t.deleteIds, restore: t.restore });
}

/** Log a draft. Returns the cleared draft on success, or null. */
/** Log a draft. Ignores a second submit (double-click, Enter + click) while one is still saving. */
export async function log(d) {
  if (S.logging) return null;
  set({ logging: true });
  try {
    const e = await call('addEntry', { input: draftInput(d) });
    await reload();
    if (e) {
      const who = e.who ? ` · ${e.who}` : '';
      if (e.planned) showToast(`Planned ${Day.fmt(e.minutes / 60)} h${who} for ${Day.medium(e.date)} — it counts once you confirm it then`, { deleteIds: [e.id] });
      else showToast(`Logged ${Day.fmt(e.minutes / 60)} h · ${e.activity}${who} · ${Day.medium(e.date)}`, { deleteIds: [e.id] });
    }
    // keep date/category/site — likely the same next time; clear the rest
    return { ...d, who: null, note: '', specify: '', instrumentIds: [] };
  } catch (err) {
    set({ alert: errText(err) });
    return null;
  } finally {
    set({ logging: false });
  }
}

export async function duplicateToToday(id) {
  if (await run('duplicateToToday', { id }) !== undefined) showToast('Duplicated to today');
}

export async function deleteEntries(ids) {
  if (await run('deleteEntries', { ids }) !== undefined) showToast(`Deleted ${Day.plural(ids.length, 'session')}`);
}

export async function confirmAll() {
  const n = toConfirmCount();
  if (await run('confirmAll') !== undefined) showToast(`Confirmed ${Day.plural(n, 'session')}`);
}

export const confirmSlot = o => run('confirmSlot', { id: o.slot.id, date: o.date });
export const skipSlot = o => run('skipSlot', { id: o.slot.id, date: o.date });

export async function dropPlanned(e) {
  if (await run('deleteEntries', { ids: [e.id] }) !== undefined) showToast(`Removed the planned ${Day.medium(e.date)} session`);
}

export function toConfirm() {
  if (!S.data) return [];
  const a = S.data.pending.map(o => ({ kind: 'slot', id: 's' + o.id, date: o.date, o }));
  const b = S.data.duePlanned.map(e => ({ kind: 'planned', id: 'p' + e.id, date: e.date, e }));
  return [...a, ...b].sort((x, y) => (x.date < y.date ? -1 : x.date > y.date ? 1 : 0));
}
export const toConfirmCount = () => (S.data ? S.data.pending.length + S.data.duePlanned.length : 0);

export async function startLog(who) {
  const c = who.kind === 'client' ? client(who.id) : null;
  let d = { ...S.logDraft, category: c && c.kind === 'assessment' ? 'assessment' : 'intervention', who };
  d = await applyWhoDefaults(d);
  set({ logDraft: d });
  navigate('log');
}

export function bannerMessages() {
  if (!S.data) return [];
  if (!S.data.sites.length) return ['Start in Setup: add your practicum site, then add clients.'];
  const m = [];
  if (S.data.daysSinceLast != null && S.data.daysSinceLast >= 3) m.push(`Nothing logged in ${S.data.daysSinceLast} days.`);
  const n = toConfirmCount();
  if (n > 0) m.push(`${Day.plural(n, 'session')} to confirm.`);
  return m;
}

// ---- sheets & menus ----
export const openSheet = (type, props = {}) => set({ sheet: { type, props, key: Math.random() }, menu: null });
export function closeSheet() {
  const was = S.sheet;
  set({ sheet: null });
  if (was && was.type === 'recap') recapDismissed();
}
export const openMenu = (ev, items) => {
  ev.preventDefault(); ev.stopPropagation();
  set({ menu: { x: ev.clientX, y: ev.clientY, items } });
};
/** A yes/no dialog. buttons: [{label, role: 'destructive'|'cancel'|undefined, action}] */
export const ask = (title, message, buttons) => set({ confirm: { title, message, buttons } });

// ---- weekly recap ----
export function checkRecap() {
  const d = S.data;
  if (!d || S.sheet || S.confirm) return;
  const friday = d.lastCompletedFriday;
  if ((d.recapSeen || '') >= friday || !d.firstRecapFriday || d.firstRecapFriday > friday) return;
  openSheet('recap', { friday, auto: true });
}
export const showRecap = () => openSheet('recap', { friday: S.data.lastCompletedFriday });
export async function recapDismissed() { await call('recapSeen').catch(() => {}); await reload(); }

/** Sheet components by type; modules register theirs (avoids import cycles). */
export const SHEETS = {};
