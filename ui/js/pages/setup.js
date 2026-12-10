// Setup: sites, supervisors, semesters, instruments, internship date, appearance, data folder.
import { html, useState, useRef } from '../vendor/preact-htm.js';
import { call, errText } from '../api.js';
import * as Day from '../day.js';
import { S, set, run, SHEETS, openSheet, closeSheet, openMenu, ask, showToast, refreshStatus, reload, semContains, activeSites,
  CATS, CAT_LABEL, CAT_COLOR, COLOR_PRESETS, resolvedHex } from '../store.js';
import { Icon, CAT_ICON, Avatar, Pill, Chip, CatBar, Seg, Select, Sheet, SheetFoot, GBox, GRow, TextInput, DateInput, MenuButton, useLoad } from '../components.js';

const siteDates = s => (s.startDate && s.endDate ? `${Day.medium(s.startDate)} – ${Day.medium(s.endDate)}`
  : s.startDate ? `since ${Day.medium(s.startDate)}` : s.endDate ? `until ${Day.medium(s.endDate)}` : '');
const listRow = (icon, title, sub, right) => html`<div class="gr">${icon}<div class="col grow" style="gap:2px">${title}<span class="small muted">${sub}</span></div>${right}</div>`;

export function SetupPage() {
  const d = S.data, st = S.status;
  const [newInst, setNewInst] = useState('');
  const today = Day.today();
  async function addInstrument() {
    if (!newInst.trim()) return;
    if (await run('addInstrument', { name: newInst }) !== undefined) setNewInst('');
  }
  async function moveData() {
    try {
      const path = await call('pickFolder', { title: 'Move your data folder here' });
      if (!path) return;
      const r = await call('moveDataFolder', { path });
      await refreshStatus(); await reload();
      ask('Data folder moved', `Your data was copied to ${r.new} and the app is now using it.\n\nThe old copy is still in ${r.old} — delete it yourself once you've checked the new one.`, [{ label: 'OK' }]);
    } catch (e) { set({ alert: errText(e) }); }
  }
  async function changeExport() {
    try {
      const path = await call('pickFolder', { title: 'Choose a folder for exports', start: st.exportDir });
      if (!path) return;
      await call('setExportFolder', { path }); await refreshStatus();
    } catch (e) { set({ alert: errText(e) }); }
  }
  async function backupNow() {
    try { const p = await call('backupNow'); showToast(`Backed up to ${String(p).split(/[\\/]/).pop()}`); } catch (e) { set({ alert: errText(e) }); }
  }
  const presets = S.vocab.semesterPresets;

  return html`<div class="form-grouped" style="max-width:820px;margin:0 auto;padding-bottom:20px">
    ${GBox({ head: 'Practicum Sites', foot: d.sites.length ? null : 'Start here — every session belongs to a site.', children: [
      ...d.sites.map(s => listRow(html`<span style="color:var(--blue);width:24px;display:inline-flex">${Icon('building')}</span>`,
        html`<span style="font-weight:550">${s.name}</span>`, [s.settingType, s.degreeProgram, siteDates(s)].filter(Boolean).join(' · '),
        [s.active ? null : html`<${Pill} text="Hidden"/>`, html`<button class="btn sm" onClick=${() => openSheet('site', { site: s })}>Edit…</button>`])),
      html`<div class="gr"><button class="btn link" style="padding:0" onClick=${() => openSheet('site', {})}>${Icon('plus')}Add Site…</button></div>`] })}

    ${GBox({ head: 'Supervisors', children: [
      ...d.supervisors.map(s => listRow(html`<${Avatar} name=${s.name} size=${24}/>`, html`<span style="font-weight:550">${s.name}</span>`,
        [s.shortType, s.siteName || ''].filter(Boolean).join(' · '),
        [s.active ? null : html`<${Pill} text="Hidden"/>`, html`<button class="btn sm" onClick=${() => openSheet('supervisor', { sup: s })}>Edit…</button>`])),
      html`<div class="gr"><button class="btn link" style="padding:0" onClick=${() => openSheet('supervisor', {})}>${Icon('plus')}Add Supervisor…</button></div>`] })}

    ${GBox({ head: 'Semesters', foot: "Add each semester's first day (usually the first day of classes); it runs until the next one starts. Its supervisor is whoever you had the most supervision with, unless you pick one, and supervision with a neighboring semester's supervisor counts toward that semester.", children: [
      ...[...d.semesters].reverse().map(s => listRow(html`<span style=${`color:${semContains(s, today) ? 'var(--green)' : 'var(--indigo)'};width:24px;display:inline-flex`}>${Icon('grad')}</span>`,
        html`<span class="row" style="gap:6px"><span style="font-weight:550">${s.name}</span>${semContains(s, today) ? html`<${Pill} text="Now" color="var(--green)"/>` : null}</span>`,
        [s.rangeText, s.supervisorName ? s.supervisorName + (s.supervisorId == null ? ' (from supervision)' : '') : null, s.sessions > 0 ? `${Day.hrs(s.minutes)} h` : null].filter(Boolean).join(' · '),
        html`<button class="btn sm" onClick=${() => openSheet('semester', { semester: s })}>Edit…</button>`)),
      html`<div class="gr"><button class="btn link" style="padding:0" onClick=${() => openSheet('semester', {})}>${Icon('plus')}Add Semester…</button>
        ${d.semesters.length ? null : html`<${MenuButton} cls="btn sm" items=${presets.map(p => ({ label: p.title, action: async () => {
          const n = await run('addPresetSemesters', { preset: p.id });
          if (typeof n === 'number') showToast(`Added ${n} semesters`);
        } }))}>Use a Preset${Icon('down')}</${MenuButton}>`}</div>`] })}

    ${GBox({ head: 'Assessment Instruments', foot: 'Right-click an instrument to rename or hide it.', children: [
      html`<div class="gr"><div class="chips">${d.instruments.map(i => html`<span key=${i.id} class="chip" title="Right-click to rename or hide"
          style=${`--c:${CAT_COLOR.assessment};background:color-mix(in srgb, ${CAT_COLOR.assessment} ${i.active ? 14 : 5}%, transparent);${i.active ? '' : 'color:var(--text-2);text-decoration:line-through'}`}
          onContextMenu=${ev => openMenu(ev, [{ label: 'Rename…', icon: 'pencil', action: () => openSheet('renameInstrument', { inst: i }) },
            { label: i.active ? 'Hide' : 'Show', icon: i.active ? 'x' : 'check', action: () => run('updateInstrument', { id: i.id, name: i.name, active: !i.active }) }])}>${i.name}</span>`)}</div></div>`,
      html`<div class="gr"><${TextInput} value=${newInst} onInput=${setNewInst} placeholder="e.g. WAIS-IV, PAI, SCID-5" onEnter=${addInstrument}/>
        <button class="btn" disabled=${!newInst.trim()} onClick=${addInstrument}>Add</button></div>`] })}

    ${GBox({ head: 'Internship', foot: 'Used to project anticipated hours on the AAPI Summary.', children:
      html`<${GRow} label="Internship start date"><${DateInput} value=${d.internshipStart} onChange=${v => run('setMeta', { key: 'internship_start', value: v })}/></${GRow}>` })}

    <${AppearanceBox}/>

    ${GBox({ head: 'Data & Privacy', foot: html`<span class="row top" style="gap:6px">${Icon('lock')}<span>The app never stores client data inside itself. Daily backups are kept in the data folder (last 30). Use pseudonyms only — no names, birthdates or contact details.</span></span>`, children: [
      html`<${GRow} label="Data folder"><span class="ellipsis selectable" title=${st.dataDir} style="direction:rtl;text-align:left"><bdi>${st.dataDir}</bdi></span></${GRow}>`,
      st.envOverride ? html`<div class="gr small" style="color:var(--orange)">Using the APPIC_TRACKER_DATA folder from the environment.</div>` : null,
      html`<div class="gr"><button class="btn" onClick=${() => call('reveal', { path: st.dbPath }).catch(e => set({ alert: errText(e) }))}>${st.platform === 'macos' ? 'Show in Finder' : 'Show in Folder'}</button>
        <button class="btn" disabled=${!!st.envOverride} onClick=${moveData}>Move Data Folder…</button><button class="btn" onClick=${backupNow}>Back Up Now</button></div>`,
      html`<${GRow} label="Exports"><span class="ellipsis selectable" title=${st.exportDir} style="direction:rtl;text-align:left"><bdi>${st.exportDir}</bdi></span></${GRow}>`,
      html`<div class="gr"><button class="btn" onClick=${changeExport}>Change Export Folder…</button></div>`] })}
    <div class="tiny faint" style="text-align:center">Clinical Hours Tracker ${st.version}</div>
  </div>`;
}

// ---------- Appearance ----------

const THEMES = [['system', 'Match System', 'display'], ['light', 'Light', 'sun'], ['dark', 'Dark', 'moon']];
/** The built-in category colors (each has a light and a dark version). */
const BUILTIN = { intervention: 'var(--blue)', assessment: 'var(--purple)', supervision: 'var(--orange)', support: 'var(--teal)' };

/** "#3B82F6", "3b82f6", "#38f" → "#3b82f6"; anything else → null. */
const toHex = t => {
  const h = String(t).trim().replace(/^#/, '');
  if (!/^([0-9a-f]{3}|[0-9a-f]{6})$/i.test(h)) return null;
  return '#' + (h.length === 3 ? [...h].map(c => c + c).join('') : h).toLowerCase();
};
const luminance = hex => {
  const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(v => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
/** WCAG contrast ratio, 1–21. A custom color under 2 against the page is hard to read as text. */
const contrast = (a, b) => { const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

function AppearanceBox() {
  const a = S.status.appearance || {};
  const theme = a.theme || 'system', colors = a.colors || {};
  const [live, setLive] = useState({});     // picker colors shown before they're saved
  const [typed, setTyped] = useState({});   // hex codes being typed
  const timer = useRef(null), pending = useRef({});
  const without = (o, k) => { const x = { ...o }; delete x[k]; return x; };

  /** Save a change on top of the latest saved setting. Every window repaints from the "changed" event. */
  async function save(change) {
    const cur = S.status.appearance || {};
    try { await call('setAppearance', { appearance: { theme: cur.theme || 'system', colors: cur.colors || {}, ...change } }); }
    catch (e) { set({ alert: errText(e) }); }
    await refreshStatus();
    setLive({});
  }
  function setColor(c, hex) {
    clearTimeout(timer.current); pending.current = {};
    setTyped(t => without(t, c));
    const next = hex ? { ...(S.status.appearance.colors || {}), [c]: hex } : without(S.status.appearance.colors || {}, c);
    return save({ colors: next });
  }
  /** Dragging in the color picker: repaint at once, save when it settles. */
  function pick(c, hex) {
    document.documentElement.style.setProperty(`--cat-${c}`, hex);
    pending.current = { ...pending.current, [c]: hex };
    setLive({ ...pending.current });
    setTyped(t => without(t, c));
    clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      const p = pending.current; pending.current = {};
      save({ colors: { ...(S.status.appearance.colors || {}), ...p } });
    }, 400);
  }
  function commitTyped(c, shown) {
    if (typed[c] == null) return;
    const h = toHex(typed[c]);
    if (!h) return;                                  // leave it red until it's fixed
    if (h === shown) setTyped(t => without(t, c)); else setColor(c, h);
  }

  const card = resolvedHex('var(--card)');
  const darkBg = luminance(card) < 0.4;
  const samePreset = p => CATS.every(c => (p.colors[c] || '') === (colors[c] || ''));
  const preset = COLOR_PRESETS.find(samePreset);

  const rows = CATS.map(c => {
    const shown = live[c] || colors[c] || resolvedHex(BUILTIN[c]);
    const bad = typed[c] != null && !toHex(typed[c]);
    const note = bad ? html`<span style="color:var(--red)">Not a hex code. Use one like #3b82f6.</span>`
      : (colors[c] || live[c]) && contrast(shown, card) < 2 ? html`<span style="color:var(--orange)">Hard to read as text on a ${darkBg ? 'dark' : 'light'} background</span>`
      : colors[c] || live[c] ? 'Custom color' : 'Default — adjusts for light and dark mode';
    return html`<div key=${c} class="gr">
      <span style=${`color:${CAT_COLOR[c]};width:24px;display:inline-flex`}>${Icon(CAT_ICON[c])}</span>
      <div class="col grow" style="gap:2px"><span style="font-weight:550">${CAT_LABEL[c]}</span><span class="small muted">${note}</span></div>
      <input type="color" class="swatch" value=${shown} title=${`Pick a color for ${CAT_LABEL[c]}`} onInput=${ev => pick(c, ev.target.value)}/>
      <input type="text" class=${'hex' + (bad ? ' bad' : '')} value=${typed[c] ?? shown} maxlength="7" spellcheck="false" aria-label=${`${CAT_LABEL[c]} hex code`}
        title="A hex color code, like #3b82f6" onInput=${ev => setTyped({ ...typed, [c]: ev.target.value })}
        onKeyDown=${ev => { if (ev.key === 'Enter') { ev.preventDefault(); commitTyped(c, shown); } }}
        onBlur=${() => commitTyped(c, shown)}/>
      <button class="btn sm" disabled=${!colors[c]} title="Go back to the built-in color" onClick=${() => setColor(c, null)}>Reset</button>
    </div>`;
  });

  return GBox({ head: 'Appearance',
    foot: 'Custom colors are used in both light and dark mode; the default colors adjust to each. These settings are saved on this computer, not in your data folder.',
    children: [
      html`<${GRow} key="t" label="Light or dark"><${Seg} value=${theme} onChange=${t => save({ theme: t })} options=${THEMES}/></${GRow}>`,
      html`<div key="p" class="gr" style="align-items:flex-start"><label style="padding-top:9px">Category colors</label>
        <div class="col grow" style="gap:6px"><div class="presets">${COLOR_PRESETS.map(p => html`<button key=${p.id} class=${'preset' + (samePreset(p) ? ' on' : '')}
          title=${p.id === 'default' ? 'The built-in colors' : `${p.name}: ${CATS.map(c => `${CAT_LABEL[c]} ${p.colors[c]}`).join(', ')}`}
          onClick=${() => { clearTimeout(timer.current); pending.current = {}; setTyped({}); save({ colors: p.colors }); }}>
          <span class="swatches">${CATS.map(c => html`<span key=${c} style=${`background:${p.colors[c] || BUILTIN[c]}`}></span>`)}</span>
          <span>${p.name}</span></button>`)}</div>
          ${preset ? null : html`<span class="small muted">Using your own colors. Pick a preset to start over.</span>`}</div></div>`,
      ...rows,
      html`<div key="v" class="gr" style="align-items:flex-start"><label style="padding-top:5px">Preview</label>
        <div class="col grow" style="gap:10px">
          <div class="chips">${CATS.map(c => html`<${Chip} key=${c} text=${CAT_LABEL[c]} icon=${CAT_ICON[c]} on=${true} color=${CAT_COLOR[c]}/>`)}</div>
          <div class="chips">${CATS.map(c => html`<${Pill} key=${c} text=${CAT_LABEL[c]} icon=${CAT_ICON[c]} color=${CAT_COLOR[c]}/>`)}</div>
          <${CatBar} parts=${{ intervention: 40, assessment: 25, supervision: 20, support: 15 }}/>
        </div></div>`,
    ] });
}

SHEETS.site = function SiteSheet({ site }) {
  const V = S.vocab;
  const [v, setV] = useState(() => site ? { name: site.name, type: site.settingType, degree: site.degreeProgram, hasStart: !!site.startDate, start: site.startDate || Day.today(),
    hasEnd: !!site.endDate, end: site.endDate || Day.today(), notes: site.notes || '', active: site.active }
    : { name: '', type: V.settingTypes[2], degree: 'Doctoral', hasStart: false, start: Day.today(), hasEnd: false, end: Day.today(), notes: '', active: true });
  const put = p => setV({ ...v, ...p });
  async function save() {
    const a = { name: v.name, settingType: v.type, degreeProgram: v.degree, startDate: v.hasStart ? v.start : null, endDate: v.hasEnd ? v.end : null, notes: v.notes };
    const ok = site ? await run('updateSite', { id: site.id, ...a, active: v.active }) : await run('addSite', a);
    if (ok !== undefined) closeSheet();
  }
  return html`<${Sheet} title=${site ? 'Edit Site' : 'New Site'} width=${560} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: site ? 'Save' : 'Add Site', onConfirm: save, disabled: !v.name.trim() })}>
    <div class="form-grouped">${GBox({ children: [
      html`<${GRow} key="n" label="Site name"><${TextInput} value=${v.name} onInput=${x => put({ name: x })} placeholder="e.g. University Training Clinic" autofocus/></${GRow}>`,
      html`<${GRow} key="t" label="AAPI setting type"><${Select} cls="full" value=${v.type} onChange=${x => put({ type: x })} options=${V.settingTypes.map(t => [t, t])}/></${GRow}>`,
      html`<${GRow} key="d" label="Degree program"><${Seg} value=${v.degree} onChange=${x => put({ degree: x })} options=${V.degrees.map(t => [t, t])}/></${GRow}>`,
      html`<${GRow} key="hs" label="Start date"><input type="checkbox" checked=${v.hasStart} onChange=${ev => put({ hasStart: ev.target.checked })}/></${GRow}>`,
      v.hasStart ? html`<${GRow} key="s" label="Started"><${DateInput} value=${v.start} onChange=${x => put({ start: x })}/></${GRow}>` : null,
      html`<${GRow} key="he" label="End date"><input type="checkbox" checked=${v.hasEnd} onChange=${ev => put({ hasEnd: ev.target.checked })}/></${GRow}>`,
      v.hasEnd ? html`<${GRow} key="e" label="Ended"><${DateInput} value=${v.end} onChange=${x => put({ end: x })}/></${GRow}>` : null,
      html`<${GRow} key="no" label="Notes"><${TextInput} value=${v.notes} onInput=${x => put({ notes: x })} placeholder="Optional"/></${GRow}>`,
      site ? html`<${GRow} key="a" label="Show in pickers"><input type="checkbox" checked=${v.active} onChange=${ev => put({ active: ev.target.checked })}/></${GRow}>` : null] })}</div>
  </${Sheet}>`;
};

SHEETS.supervisor = function SupervisorSheet({ sup }) {
  const V = S.vocab;
  const [v, setV] = useState(() => sup ? { name: sup.name, type: sup.supervisorType, siteId: sup.siteId, active: sup.active }
    : { name: '', type: V.supervisorTypes[0], siteId: (activeSites(S.data)[0] || {}).id ?? null, active: true });
  const put = p => setV({ ...v, ...p });
  async function save() {
    const ok = sup ? await run('updateSupervisor', { id: sup.id, name: v.name, supervisorType: v.type, siteId: v.siteId, active: v.active })
      : await run('addSupervisor', { name: v.name, supervisorType: v.type, siteId: v.siteId });
    if (ok !== undefined) closeSheet();
  }
  return html`<${Sheet} title=${sup ? 'Edit Supervisor' : 'New Supervisor'} width=${560} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: sup ? 'Save' : 'Add', onConfirm: save, disabled: !v.name.trim() })}>
    <div class="form-grouped">${GBox({ children: [
      html`<${GRow} key="n" label="Name"><${TextInput} value=${v.name} onInput=${x => put({ name: x })} placeholder="e.g. Dr. Rivera" autofocus/></${GRow}>`,
      html`<${GRow} key="t" label="Type"><${Select} cls="full" value=${v.type} onChange=${x => put({ type: x })} options=${V.supervisorTypes.map(t => [t, V.supervisorTypeShort[t] || t])}/></${GRow}>`,
      html`<${GRow} key="s" label="Site"><${Select} cls="full" value=${v.siteId} onChange=${x => put({ siteId: x })} options=${[[null, 'Any'], ...S.data.sites.map(s => [s.id, s.name])]}/></${GRow}>`,
      sup ? html`<${GRow} key="a" label="Show in pickers"><input type="checkbox" checked=${v.active} onChange=${ev => put({ active: ev.target.checked })}/></${GRow}>` : null] })}</div>
  </${Sheet}>`;
};

SHEETS.semester = function SemesterSheet({ semester }) {
  const [v, setV] = useState(() => semester ? { name: semester.name, start: semester.start, supervisorId: semester.supervisorId } : { name: '', start: Day.today(), supervisorId: null });
  const next = useLoad(() => (semester ? null : call('suggestedNextSemester')), []);
  const [seeded, setSeeded] = useState(false);
  if (next && !seeded) { setSeeded(true); setV({ ...v, name: next.name, start: next.start }); }
  const put = p => setV({ ...v, ...p });
  const auto = semester && semester.autoSupervisorId != null ? S.data.supervisors.find(s => s.id === semester.autoSupervisorId) : null;
  async function save() {
    const a = { name: v.name, start: v.start, supervisorId: v.supervisorId };
    const ok = semester ? await run('updateSemester', { id: semester.id, ...a }) : await run('addSemester', a);
    if (ok !== undefined) closeSheet();
  }
  const del = () => ask(`Delete ${semester.name}?`, "No sessions are deleted — they'll count toward the semester before it instead.", [
    { label: 'Delete', role: 'destructive', action: async () => { if (await run('deleteSemester', { id: semester.id }) !== undefined) closeSheet(); } },
    { label: 'Cancel', role: 'cancel' }]);
  return html`<${Sheet} title=${semester ? 'Edit Semester' : 'New Semester'} sub="It runs until the next semester starts." width=${480} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: semester ? 'Save' : 'Add', onConfirm: save, disabled: !v.name.trim() })}>
    <div class="form-grouped">${GBox({ children: [
      html`<${GRow} key="n" label="Name"><${TextInput} value=${v.name} onInput=${x => put({ name: x })} placeholder="e.g. Fall 2027" autofocus/></${GRow}>`,
      html`<${GRow} key="s" label="Starts"><${DateInput} value=${v.start} onChange=${x => put({ start: x })}/></${GRow}>`,
      html`<${GRow} key="v" label="Supervisor"><${Select} cls="full" value=${v.supervisorId} onChange=${x => put({ supervisorId: x })}
        options=${[[null, auto ? `Automatic — ${auto.name}` : 'Automatic (from supervision)'], ...S.data.supervisors.map(s => [s.id, s.name])]}/></${GRow}>`,
      semester ? html`<div key="d" class="gr"><button class="btn danger" onClick=${del}>Delete Semester…</button></div>` : null] })}</div>
  </${Sheet}>`;
};

SHEETS.renameInstrument = function RenameInstrument({ inst }) {
  const [name, setName] = useState(inst.name);
  async function save() { if (await run('updateInstrument', { id: inst.id, name, active: inst.active }) !== undefined) closeSheet(); }
  return html`<${Sheet} title="Rename instrument" width=${400} onClose=${closeSheet} footer=${SheetFoot({ confirm: 'Rename', onConfirm: save, disabled: !name.trim() })}>
    <${TextInput} value=${name} onInput=${setName} autofocus/></${Sheet}>`;
};

export const setupSubtitle = null;
