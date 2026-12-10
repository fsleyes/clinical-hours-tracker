// Clients: list by kind (assessment clients in site folders), groups with their members, and a detail pane.
import { html, useState, useEffect } from '../vendor/preact-htm.js';
import { call } from '../api.js';
import * as Day from '../day.js';
import {
  S, set, run, SHEETS, openSheet, closeSheet, openMenu, ask, showToast, startLog, sameWho, label, client, group, membersOf, activeSites, activeInstruments, CAT_COLOR,
} from '../store.js';
import {
  Icon, Avatar, Pill, Seg, Chip, Select, Sheet, SheetFoot, GBox, GRow, TextInput, DateInput, Toggle, Empty, EntryTable,
  Search, MenuButton, useLoad, usePersist,
} from '../components.js';

const KIND_ICON = { therapy: 'intervention', assessment: 'assessment' };
const KIND_LABEL = { therapy: 'Therapy', assessment: 'Assessment' };
const keep = (f, closed) => (f === 'open' ? !closed : f === 'closed' ? closed : true);
const cap = s => s.charAt(0).toUpperCase() + s.slice(1);
// "J.D." shows as JD in the round badge (not "J.")
const badgeName = m => m.initials.replace(/[^\p{L}\p{N}]/gu, '') || m.initials;

export function ClientsPage() {
  const [filter, setFilter] = useState('open');
  const [collapsed, setCollapsed] = usePersist('clientsCollapsedAssessmentSites', []);
  const [closedMembers, setClosedMembers] = usePersist('clientsCollapsedMemberGroups', []);
  const q = (S.clientsSearch || '').trim().toLowerCase();
  const m = (a, b) => !q || a.toLowerCase().includes(q) || b.toLowerCase().includes(q);
  const clients = S.data.clients.filter(c => keep(filter, c.closedOn != null) && m(c.code, c.siteName));
  const groups = S.data.groups.filter(g => keep(filter, g.closedOn != null)
    && (m(g.name, g.siteName) || membersOf(g.id).some(x => x.initials.toLowerCase().includes(q))));
  const sel = S.clientSelection;
  const exists = sel && (sel.kind === 'client' ? client(sel.id) : group(sel.id));

  const row = (who, name, subtitle, closed, isGroup, menu) => html`<div key=${who.kind + who.id}
      class=${'list-row' + (sameWho(sel, who) ? ' on' : '')} onClick=${() => set({ clientSelection: who })} onContextMenu=${ev => openMenu(ev, menu)}>
    <span style=${closed ? 'opacity:.5' : ''}><${Avatar} name=${name} size=${30} group=${isGroup}/></span>
    <div class="col grow" style="gap:1px"><span style="font-weight:550">${name}</span><span class="small muted ellipsis">${subtitle}</span></div>
    ${closed ? html`<${Pill} text="Closed"/>` : null}</div>`;
  const planned = n => (n > 0 ? ` · ${n} planned` : '');
  const clientRow = (c, showSite = true) => row({ kind: 'client', id: c.id }, c.code,
    `${showSite ? `${c.siteName} · ` : ''}${c.nSessions} sessions · ${Day.hrs(c.minutes)} h${planned(c.nPlanned)}`, c.closedOn != null, false, [
      { label: 'Edit Client…', icon: 'pencil', action: () => openSheet('client', { client: c }) },
      { label: 'Add Sessions…', icon: 'calplus', action: () => openSheet('batchSessions', { who: { kind: 'client', id: c.id } }) }, '-',
      { label: 'Delete Client…', icon: 'trash', danger: true, action: () => confirmDelete({ kind: 'client', id: c.id }) }]);

  const sections = [];
  for (const kind of ['therapy', 'assessment']) {
    const list = clients.filter(c => c.kind === kind);
    if (!list.length) continue;
    sections.push(html`<div key=${kind} class="section-head">${Icon(KIND_ICON[kind])}${kind === 'therapy' ? 'Therapy clients' : 'Assessment clients'} · ${list.length}</div>`);
    if (kind === 'therapy') { sections.push(...list.map(c => clientRow(c))); continue; }
    const order = S.data.sites.map(s => s.name);
    const bySite = {};
    for (const c of list) (bySite[c.siteName] || (bySite[c.siteName] = [])).push(c);
    const names = Object.keys(bySite).sort((a, b) => {
      const ia = order.indexOf(a) < 0 ? 1e9 : order.indexOf(a), ib = order.indexOf(b) < 0 ? 1e9 : order.indexOf(b);
      return ia - ib || (a < b ? -1 : 1);
    });
    for (const n of names) {
      const open = !!q || !collapsed.includes(n);
      sections.push(html`<button key=${'f' + n} class="nav" style="color:var(--text-2);font-weight:550;font-size:13px"
          onClick=${() => setCollapsed(open ? [...collapsed, n].sort() : collapsed.filter(x => x !== n))}>
        <span style=${`display:inline-flex;transform:rotate(${open ? 90 : 0}deg);transition:transform .15s`}>${Icon('right')}</span>${Icon('folder')}${n} · ${bySite[n].length}</button>`);
      if (open) sections.push(html`<div key=${'d' + n} style="padding-left:14px">${bySite[n].map(c => clientRow(c, false))}</div>`);
    }
  }
  if (groups.length) {
    sections.push(html`<div key="g" class="section-head">${Icon('people3')}Groups, families & couples · ${groups.length}</div>`);
    for (const g of groups) {
      sections.push(row({ kind: 'group', id: g.id }, g.name,
        `${cap(g.shortType)} · ${g.nSessions} sessions · ${Day.hrs(g.minutes)} h${planned(g.nPlanned)}`, g.closedOn != null, true, [
          { label: 'Edit…', icon: 'pencil', action: () => openSheet('group', { group: g }) },
          { label: 'Add Sessions…', icon: 'calplus', action: () => openSheet('batchSessions', { who: { kind: 'group', id: g.id } }) },
          { label: 'Add Member…', icon: 'person', action: () => openSheet('member', { groupId: g.id }) }, '-',
          { label: 'Delete…', icon: 'trash', danger: true, action: () => confirmDelete({ kind: 'group', id: g.id }) }]));
      // the people in it, listed under it (they're not clients of their own)
      const members = membersOf(g.id);
      if (!members.length) continue;
      const open = !!q || !closedMembers.includes(g.id);
      sections.push(html`<div key=${'mh' + g.id} style="padding-left:26px">
        <button class="nav" style="color:var(--text-2);font-weight:600;font-size:12px;padding:3px 8px"
            onClick=${() => setClosedMembers(open ? [...closedMembers, g.id] : closedMembers.filter(x => x !== g.id))}>
          <span style=${`display:inline-flex;transform:rotate(${open ? 90 : 0}deg);transition:transform .15s`}>${Icon('right')}</span>Members · ${members.length}</button>
        ${open ? members.map(x => html`<div key=${x.id} class="list-row" style="padding:4px 8px 4px 30px;gap:8px"
            onClick=${() => { set({ clientSelection: { kind: 'group', id: g.id } }); openSheet('member', { groupId: g.id, member: x }); }}>
          <${Avatar} name=${badgeName(x)} size=${22}/><span>${x.initials}</span>
          <span class="small muted ellipsis">${[x.gender, x.ageGroup].filter(Boolean).join(' · ')}</span></div>`) : null}
      </div>`);
    }
  }

  const none = !S.data.clients.length && !S.data.groups.length;
  return html`<div class="card p0 row top" style="flex:1;min-height:0;gap:0;align-items:stretch">
    <div class="col" style="width:330px;flex:none;gap:0;background:var(--card-2);border-right:1px solid var(--line-2)">
      <div style="padding:12px"><div class="seg" style="display:flex">${[['open', 'Open'], ['closed', 'Closed'], ['all', 'All']].map(([v, l]) =>
        html`<button key=${v} style="flex:1;justify-content:center" class=${filter === v ? 'on' : ''} onClick=${() => setFilter(v)}>${l}</button>`)}</div></div>
      <div style="overflow:auto;flex:1;padding:0 6px 10px">
        ${sections.length ? sections : none ? html`<${Empty} icon="clients" title="No clients yet" text="Add clients one at a time, or paste a whole list at once.">
            <div class="row" style="margin-top:8px"><button class="btn primary" disabled=${!S.data.sites.length} onClick=${() => openSheet('client', {})}>Add Client</button>
              <button class="btn" disabled=${!S.data.sites.length} onClick=${() => openSheet('batchClients', {})}>Batch Add Clients…</button></div></${Empty}>`
          : html`<${Empty} icon="search" title=${q ? `No results for “${S.clientsSearch}”` : 'Nothing here'} text=${q ? 'Check the spelling or try a new search.' : ''}/>`}
      </div>
    </div>
    <div class="col grow" style="min-height:0">
      ${exists ? html`<${Detail} key=${sel.kind + sel.id} who=${sel}/>`
        : html`<${Empty} icon="person" title="No client selected" text="Pick a client or group to see their sessions, details and reports."/>`}
    </div>
  </div>`;
}

export async function confirmDelete(who) {
  let i = { sessions: 0, minutes: 0, reports: 0 };
  try { i = await call('deletionImpact', who.kind === 'client' ? { clientId: who.id } : { groupId: who.id }); } catch { /* keep zeros */ }
  const name = label(who);
  const parts = [`This permanently removes ${Day.plural(i.sessions, 'session')} (${Day.hrs(i.minutes)} h)`];
  if (i.reports > 0) parts.push(Day.plural(i.reports, 'report'));
  const nMembers = who.kind === 'group' ? membersOf(who.id).length : 0;
  if (nMembers > 0) parts.push(Day.plural(nMembers, 'member record'));
  const msg = parts.join(' and ') + ", plus any recurring sessions. Those hours will no longer count toward your AAPI totals. This can't be undone (daily backups are kept in your data folder).\n\nTo keep the hours, close the case instead.";
  const x = who.kind === 'client' ? client(who.id) : group(who.id);
  const isOpen = x && x.closedOn == null;
  ask(`Delete ${name}?`, msg, [
    { label: 'Delete Permanently', role: 'destructive', action: async () => {
      if (await run(who.kind === 'client' ? 'deleteClient' : 'deleteGroup', { id: who.id }) !== undefined) {
        if (sameWho(S.clientSelection, who)) set({ clientSelection: null });
        showToast(`Deleted ${name}`);
      } } },
    isOpen ? { label: 'Close Case Instead', action: () => run(who.kind === 'client' ? 'closeClient' : 'closeGroup', { id: who.id }) } : null,
    { label: 'Cancel', role: 'cancel' },
  ].filter(Boolean));
}

function Detail({ who }) {
  const [tab, setTab] = useState('sessions');
  const c = who.kind === 'client' ? client(who.id) : null;
  const g = who.kind === 'group' ? group(who.id) : null;
  const x = c || g;
  const name = c ? c.code : g.name;
  const entries = useLoad(() => call('entries', { filter: c ? { clientId: c.id } : { groupId: g.id } }), [who.kind, who.id]) || [];
  const counted = entries.filter(e => !e.planned);
  const nPlanned = entries.length - counted.length;
  const mins = counted.reduce((a, e) => a + e.minutes, 0);
  const line = `${counted.length} sessions · ${Day.hrs(mins)} h` + (nPlanned > 0 ? ` · ${nPlanned} planned` : '')
    + (counted[0] ? ` · last seen ${Day.medium(counted[0].date)}` : '') + (x.closureNote ? ` · closed: ${x.closureNote}` : '');
  const closed = x.closedOn != null;
  const tabs = [['sessions', 'Sessions'], ...(g ? [['members', 'Members']] : []), ['details', 'Details'], ...(c ? [['reports', 'Reports']] : [])];

  return html`<div class="col" style="padding:24px;gap:16px;flex:1;min-height:0">
    <div class="row top" style="gap:16px">
      <span style=${closed ? 'opacity:.55' : ''}><${Avatar} name=${name} size=${60} group=${!!g}/></span>
      <div class="col grow" style="gap:8px">
        <div class="row" style="gap:10px"><span style="font:700 26px var(--font-round)">${name}</span>
          ${closed ? html`<${Pill} text=${`Closed ${Day.medium(x.closedOn)}`} color="var(--red)" icon="lock"/>` : html`<${Pill} text="Open" color="var(--green)" icon="circle"/>`}</div>
        <div class="row wrap" style="gap:6px">
          ${c ? [html`<${Pill} key="k" text=${KIND_LABEL[c.kind]} color=${c.kind === 'therapy' ? CAT_COLOR.intervention : CAT_COLOR.assessment} icon=${KIND_ICON[c.kind]}/>`,
            html`<${Pill} key="s" text=${c.siteName} icon="building"/>`, html`<${Pill} key="a" text=${c.ageGroup}/>`,
            c.gender ? html`<${Pill} key="g" text=${c.gender}/>` : null, c.race ? html`<${Pill} key="r" text=${c.race}/>` : null,
            c.orientation ? html`<${Pill} key="o" text=${c.orientation}/>` : null,
            ...c.disabilities.map(dd => html`<${Pill} key=${'d' + dd} text=${dd} color="var(--indigo)"/>`)] : null}
          ${g ? [html`<${Pill} key="s" text=${g.siteName} icon="building"/>`, html`<${Pill} key="t" text=${g.groupType}/>`,
            g.ageGroup ? html`<${Pill} key="a" text=${g.ageGroup}/>` : null] : null}
        </div>
        <span class="muted">${line}</span>
      </div>
    </div>
    <div class="row wrap" style="gap:8px">
      <button class="btn primary" disabled=${closed} title=${`Log a session for ${name}`} onClick=${() => startLog(who)}>${Icon('log')}Log Session</button>
      <button class="btn" title="Add several sessions at once" onClick=${() => openSheet('batchSessions', { who })}>${Icon('calplus')}Add Sessions…</button>
      <button class="btn" title=${c ? "Edit this client's ID, site, age and demographics" : "Edit this group's details"}
        onClick=${() => openSheet(c ? 'client' : 'group', c ? { client: c } : { group: g })}>${Icon('pencil')}${c ? 'Edit Client…' : 'Edit Details…'}</button>
      <span class="spacer"></span>
      ${closed ? html`<button class="btn" onClick=${() => run(c ? 'reopenClient' : 'reopenGroup', { id: x.id })}>Reopen Case</button>`
        : html`<button class="btn" title="Close this case" onClick=${() => openSheet('closeCase', { who, name })}>Close Case…</button>`}
      <${MenuButton} cls="btn icon" title="More" items=${[{ label: c ? 'Delete Client…' : 'Delete…', icon: 'trash', danger: true, action: () => confirmDelete(who) }]}>${Icon('more')}</${MenuButton}>
    </div>
    <div><${Seg} value=${tab} onChange=${setTab} options=${tabs}/></div>
    ${tab === 'sessions' ? html`<${EntryTable} entries=${entries} showWho=${false}/>`
      : tab === 'members' ? html`<${MembersTab} g=${g}/>`
      : tab === 'details' ? html`<div style="overflow:auto;flex:1;min-height:0">${c ? html`<${ClientDetails} key=${S.revision} c=${c}/>` : html`<${GroupDetails} key=${S.revision} g=${g}/>`}</div>`
      : html`<${ReportsTab} c=${c}/>`}
  </div>`;
}

// ---------- client fields ----------
export function clientDraft(c) {
  if (!c) return { code: '', siteId: activeSites(S.data)[0] ? activeSites(S.data)[0].id : null, ageGroup: '18-64 years old', race: null, gender: null,
    orientation: null, disabilities: [], hasOpened: false, openedOn: Day.today(), notes: '', kind: 'therapy' };
  return { code: c.code, siteId: c.siteId, ageGroup: c.ageGroup, race: c.race, gender: c.gender, orientation: c.orientation,
    disabilities: [...c.disabilities], hasOpened: c.openedOn != null, openedOn: c.openedOn || Day.today(), notes: c.notes || '', kind: c.designatedKind };
}
export function clientInput(d) {
  return { code: d.code, siteId: d.siteId, ageGroup: d.ageGroup, race: d.race, gender: d.gender, orientation: d.orientation,
    disabilities: S.vocab.disabilities.filter(x => d.disabilities.includes(x)), notes: d.notes ? d.notes : null,
    openedOn: d.hasOpened ? d.openedOn : null, kind: d.kind };
}

function DisabilityRow({ value, onChange }) {
  return html`<${GRow} label="Disabilities" top><div class="chips" style="justify-content:flex-end;max-width:380px">${S.vocab.disabilities.map(x =>
    html`<${Chip} key=${x} text=${x} on=${value.includes(x)} color="var(--indigo)"
      onClick=${() => onChange(value.includes(x) ? value.filter(y => y !== x) : [...value, x])}/>`)}</div></${GRow}>`;
}

function ClientFields({ d, setD }) {
  const V = S.vocab;
  const put = p => setD({ ...d, ...p });
  const opt = (lbl, key, values) => html`<${GRow} label=${lbl}><${Select} value=${d[key]} onChange=${v => put({ [key]: v })}
    options=${[[null, 'Not recorded'], ...values.map(v => [v, v])]}/></${GRow}>`;
  return html`<div class="form-grouped">
    ${GBox({ foot: 'Once they have sessions this follows the sessions: any therapy session makes them a therapy client; only assessment sessions makes them an assessment client.',
      children: html`<${GRow} label="Client type"><${Seg} value=${d.kind} onChange=${v => put({ kind: v })} options=${[['therapy', 'Therapy', 'intervention'], ['assessment', 'Assessment', 'assessment']]}/></${GRow}>` })}
    ${GBox({ children: [
      html`<${GRow} key="id" label="Client ID"><${TextInput} value=${d.code} onInput=${v => put({ code: v })} placeholder="Pseudonym, initials or ID — never a full name" autofocus=${!d.code}/></${GRow}>`,
      html`<${GRow} key="s" label="Site"><${Select} value=${d.siteId} onChange=${v => put({ siteId: v })} options=${[...(d.siteId == null ? [[null, 'Choose…']] : []), ...S.data.sites.map(s => [s.id, s.name])]}/></${GRow}>`,
      html`<${GRow} key="a" label="Age group"><${Select} value=${d.ageGroup} onChange=${v => put({ ageGroup: v })} options=${V.clientAges.map(a => [a, a])}/></${GRow}>`,
      html`<${GRow} key="o" label="Record case-opened date"><input type="checkbox" checked=${d.hasOpened} onChange=${ev => put({ hasOpened: ev.target.checked })}/></${GRow}>`,
      d.hasOpened ? html`<${GRow} key="od" label="Opened"><${DateInput} value=${d.openedOn} onChange=${v => put({ openedOn: v })}/></${GRow}>` : null] })}
    ${GBox({ head: 'Demographics', children: [
      opt('Race / ethnicity', 'race', V.races), opt('Gender', 'gender', V.genders), opt('Sexual orientation', 'orientation', V.orientations),
      html`<${DisabilityRow} key="d" value=${d.disabilities} onChange=${v => put({ disabilities: v })}/>`] })}
    ${GBox({ head: 'Notes', children: html`<div class="gr"><textarea class="full" rows="3" placeholder="Optional — no identifying details" value=${d.notes}
      onInput=${ev => put({ notes: ev.target.value })}></textarea></div>` })}
  </div>`;
}

function ClientDetails({ c }) {
  const [d, setD] = useState(() => clientDraft(c));
  const same = JSON.stringify(clientInput(d)) === JSON.stringify(clientInput(clientDraft(c)));
  return html`<div class="col" style="gap:12px">
    <${ClientFields} d=${d} setD=${setD}/>
    <div class="row"><span class="spacer"></span><button class="btn" disabled=${same} onClick=${() => setD(clientDraft(c))}>Revert</button>
      <button class="btn primary" disabled=${same} onClick=${() => run('updateClient', { id: c.id, input: clientInput(d) })}>Save Changes</button></div>
  </div>`;
}

// ---------- group fields ----------
const groupDraft = g => (g ? { name: g.name, groupType: g.groupType, siteId: g.siteId, ageGroup: g.ageGroup, notes: g.notes || '' }
  : { name: '', groupType: 'Group Therapy', siteId: activeSites(S.data)[0] ? activeSites(S.data)[0].id : null, ageGroup: null, notes: '' });

/** What saving the group `g` as `type` will also change, in words; null if nothing. */
function useSwitchNote(g, type) {
  const n = useLoad(() => (g ? call('sessionsToSwitch', { id: g.id, groupType: type }) : null), [g && g.id, type]);
  if (!g || !n || n.sessions + n.recurring === 0) return null;
  const activity = Object.entries(S.vocab.groupServiceToGroupType).find(([, t]) => t === type)[0];
  const parts = [];
  if (n.sessions) parts.push(Day.plural(n.sessions, 'session'));
  if (n.recurring) parts.push(Day.plural(n.recurring, 'recurring session'));
  return `Saving also changes ${parts.join(' and ')} to ${activity}.`;
}

function GroupFields({ d, setD, note }) {
  const V = S.vocab;
  const put = p => setD({ ...d, ...p });
  return html`<div class="form-grouped">
    ${GBox({ foot: note, children: [
      html`<${GRow} key="n" label="Name"><${TextInput} value=${d.name} onInput=${v => put({ name: v })} placeholder="e.g. DBT Skills Group (co-lead), Family R" autofocus=${!d.name}/></${GRow}>`,
      html`<${GRow} key="t" label="Type"><${Select} value=${d.groupType} onChange=${v => put({ groupType: v })} options=${V.groupTypes.map(t => [t, t])}/></${GRow}>`,
      html`<${GRow} key="s" label="Site"><${Select} value=${d.siteId} onChange=${v => put({ siteId: v })} options=${[...(d.siteId == null ? [[null, 'Choose…']] : []), ...S.data.sites.map(s => [s.id, s.name])]}/></${GRow}>`,
      html`<${GRow} key="a" label="Member ages"><${Select} value=${d.ageGroup} onChange=${v => put({ ageGroup: v })} options=${[[null, 'Not applicable'], ...V.groupAges.map(a => [a, a])]}/></${GRow}>`] })}
    ${GBox({ head: 'Notes', children: html`<div class="gr"><textarea class="full" rows="3" placeholder="Optional" value=${d.notes} onInput=${ev => put({ notes: ev.target.value })}></textarea></div>` })}
  </div>`;
}
const groupArgs = d => ({ name: d.name, groupType: d.groupType, siteId: d.siteId, ageGroup: d.ageGroup, notes: d.notes });

function GroupDetails({ g }) {
  const [d, setD] = useState(() => groupDraft(g));
  const same = JSON.stringify(d) === JSON.stringify(groupDraft(g));
  const note = useSwitchNote(g, d.groupType);
  // Save is also enabled when sessions don't match the type yet, so saving fixes them
  return html`<div class="col" style="gap:12px">
    <${GroupFields} d=${d} setD=${setD} note=${note}/>
    <div class="row"><span class="spacer"></span><button class="btn" disabled=${same} onClick=${() => setD(groupDraft(g))}>Revert</button>
      <button class="btn primary" disabled=${same && !note} onClick=${() => run('updateGroup', { id: g.id, ...groupArgs(d) })}>Save Changes</button></div>
  </div>`;
}

// ---------- members (people in a group, family or couple) ----------
function MembersTab({ g }) {
  const members = membersOf(g.id);
  const edit = m => openSheet('member', { groupId: g.id, member: m });
  const remove = m => ask(`Remove ${m.initials} from this group?`, "Their initials, demographics and notes are deleted. The group's sessions and hours don't change.", [
    { label: 'Remove', role: 'destructive', action: () => run('deleteMember', { id: m.id }) },
    { label: 'Cancel', role: 'cancel' }]);
  const menu = m => [{ label: 'Edit…', icon: 'pencil', action: () => edit(m) },
    { label: 'Remove from Group…', icon: 'trash', danger: true, action: () => remove(m) }];
  return html`<div class="col" style="gap:10px;flex:1;min-height:0">
    <div class="row top"><span class="muted grow">Members aren't listed as individual clients. Each one counts in your AAPI client demographics once there's a session.</span>
      <button class="btn" onClick=${() => openSheet('member', { groupId: g.id })}>${Icon('plus')}Add Member…</button></div>
    ${members.length ? html`<div class="col" style="gap:8px;overflow:auto;flex:1;min-height:0">${members.map(m => {
        const demo = [m.ageGroup, m.gender, m.race, m.orientation].filter(Boolean);
        return html`<div key=${m.id} class="row top" style="gap:12px;padding:12px;border-radius:10px;background:var(--hover);flex:none" onContextMenu=${ev => openMenu(ev, menu(m))}>
          <${Avatar} name=${badgeName(m)} size=${34}/>
          <div class="col grow" style="gap:6px"><span style="font-weight:600">${m.initials}</span>
            ${demo.length || m.disabilities.length
              ? html`<div class="row wrap" style="gap:6px">${demo.map(x => html`<${Pill} key=${x} text=${x}/>`)}${m.disabilities.map(x => html`<${Pill} key=${'d' + x} text=${x} color="var(--indigo)"/>`)}</div>`
              : html`<span class="small muted">No demographics recorded</span>`}
            ${m.notes ? html`<span class="muted" style="user-select:text">${m.notes}</span>` : null}</div>
          <button class="btn" onClick=${() => edit(m)}>Edit…</button>
          <${MenuButton} cls="btn icon" title="More" items=${[{ label: 'Remove from Group…', icon: 'trash', danger: true, action: () => remove(m) }]}>${Icon('more')}</${MenuButton}>
        </div>`;
      })}</div>`
      : html`<${Empty} icon="people3" title="No members yet" text="Add each person's initials and anything you want to remember about them."/>`}
  </div>`;
}

SHEETS.member = function MemberEditorSheet({ groupId, member }) {
  const V = S.vocab;
  const [d, setD] = useState(() => (member
    ? { initials: member.initials, ageGroup: member.ageGroup, race: member.race, gender: member.gender,
        orientation: member.orientation, disabilities: [...member.disabilities], notes: member.notes || '' }
    : { initials: '', ageGroup: null, race: null, gender: null, orientation: null, disabilities: [], notes: '' }));
  const put = p => setD({ ...d, ...p });
  const opt = (lbl, key, values) => html`<${GRow} key=${key} label=${lbl}><${Select} value=${d[key]} onChange=${v => put({ [key]: v })}
    options=${[[null, 'Not recorded'], ...values.map(v => [v, v])]}/></${GRow}>`;
  async function save() {
    const input = { ...d, disabilities: V.disabilities.filter(x => d.disabilities.includes(x)), notes: d.notes || null };
    const ok = member ? await run('updateMember', { id: member.id, input }) : await run('addMember', { groupId, input });
    if (ok !== undefined) closeSheet();
  }
  const g = group(groupId);
  return html`<${Sheet} title=${member ? `Edit ${member.initials}` : 'New Member'} sub=${`${g ? g.name : 'Group'} · Initials only, never a full name.`}
    width=${600} onClose=${closeSheet} footer=${SheetFoot({ confirm: member ? 'Save Changes' : 'Add Member', onConfirm: save, disabled: !d.initials.trim() })}>
    <div class="form-grouped">
      ${GBox({ children: [
        html`<${GRow} key="i" label="Initials"><${TextInput} value=${d.initials} onInput=${v => put({ initials: v })} placeholder="e.g. J.D." autofocus=${!member}/></${GRow}>`,
        opt('Age group', 'ageGroup', V.clientAges)] })}
      ${GBox({ head: 'Demographics', children: [
        opt('Race / ethnicity', 'race', V.races), opt('Gender', 'gender', V.genders), opt('Sexual orientation', 'orientation', V.orientations),
        html`<${DisabilityRow} key="d" value=${d.disabilities} onChange=${v => put({ disabilities: v })}/>`] })}
      ${GBox({ head: 'Notes', children: html`<div class="gr"><textarea class="full" rows="3" placeholder="Optional — no identifying details" value=${d.notes}
        onInput=${ev => put({ notes: ev.target.value })}></textarea></div>` })}
    </div></${Sheet}>`;
};

// ---------- sheets ----------
SHEETS.client = function ClientEditorSheet({ client: c }) {
  const [d, setD] = useState(() => clientDraft(c));
  const [closedAlready, setClosedAlready] = useState(false);
  const [closedOn, setClosedOn] = useState(Day.today());
  const [reason, setReason] = useState('');
  async function save() {
    if (c) { if (await run('updateClient', { id: c.id, input: clientInput(d) }) !== undefined) closeSheet(); return; }
    const id = await run('addClient', { input: clientInput(d), closed: closedAlready ? [closedOn, reason || null] : null });
    if (typeof id === 'number') { closeSheet(); set({ clientSelection: { kind: 'client', id } }); }
  }
  return html`<${Sheet} title=${c ? `Edit ${c.code}` : 'New Client'} sub="Use a pseudonym or ID only." width=${600} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: c ? 'Save Changes' : 'Add Client', onConfirm: save, disabled: !d.code.trim() })}>
    <${ClientFields} d=${d} setD=${setD}/>
    ${c ? null : html`<div class="form-grouped" style="margin-top:14px">${GBox({ head: 'Case status',
      foot: "For a client you've already finished with: their sessions still count, but they won't appear in quick-log.",
      children: [html`<${GRow} key="t" label="Case already closed"><input type="checkbox" checked=${closedAlready} onChange=${ev => setClosedAlready(ev.target.checked)}/></${GRow}>`,
        closedAlready ? html`<${GRow} key="d" label="Closed on"><${DateInput} value=${closedOn} onChange=${setClosedOn}/></${GRow}>` : null,
        closedAlready ? html`<${GRow} key="r" label="Reason"><${TextInput} value=${reason} onInput=${setReason} placeholder="Optional — e.g. goals met, transferred"/></${GRow}>` : null] })}</div>`}
  </${Sheet}>`;
};

SHEETS.group = function GroupEditorSheet({ group: g }) {
  const [d, setD] = useState(() => groupDraft(g));
  const note = useSwitchNote(g, d.groupType);
  async function save() {
    if (g) { if (await run('updateGroup', { id: g.id, ...groupArgs(d) }) !== undefined) closeSheet(); return; }
    const id = await run('addGroup', groupArgs(d));
    if (typeof id === 'number') { closeSheet(); set({ clientSelection: { kind: 'group', id } }); }
  }
  return html`<${Sheet} title=${g ? `Edit ${g.name}` : 'New Group, Family or Couple'} width=${560} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: g ? 'Save Changes' : 'Add', onConfirm: save, disabled: !d.name.trim() })}>
    <${GroupFields} d=${d} setD=${setD} note=${note}/></${Sheet}>`;
};

SHEETS.closeCase = function CloseCaseSheet({ who, name }) {
  const [date, setDate] = useState(Day.today());
  const [reason, setReason] = useState('');
  const last = useLoad(() => call('lastEntry', who.kind === 'client' ? { clientId: who.id } : { groupId: who.id }));
  async function save() {
    if (await run(who.kind === 'client' ? 'closeClient' : 'closeGroup', { id: who.id, closedOn: date, note: reason }) !== undefined) closeSheet();
  }
  return html`<${Sheet} title=${`Close ${name}'s case`} sub=${last ? `Last session ${Day.medium(last.date)}.` : null} width=${560} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: 'Close Case', onConfirm: save, destructive: true })}>
    <div class="form-grouped">${GBox({ children: [
      html`<${GRow} key="d" label="Closed on"><${DateInput} value=${date} onChange=${setDate}/></${GRow}>`,
      html`<${GRow} key="r" label="Reason"><${TextInput} value=${reason} onInput=${setReason} placeholder="Optional — e.g. goals met, transferred, dropped out" autofocus/></${GRow}>`] })}
      <div class="row top muted small" style="gap:8px">${Icon('info')}<span>They'll leave the quick-log list and their recurring sessions stop. Their hours still count, and you can reopen any time.</span></div>
    </div></${Sheet}>`;
};

// ---------- reports ----------
function ReportsTab({ c }) {
  const reports = useLoad(() => call('reports', { clientId: c.id }), [c.id]) || [];
  const [sel, setSel] = useState(new Set());
  const one = sel.size === 1 ? reports.find(r => sel.has(r.id)) : null;
  const edit = r => openSheet('report', { client: c, report: r });
  const del = ids => { setSel(new Set()); run('deleteReports', { ids: [...ids] }); };
  const menu = (ev, r) => {
    let ids = sel;
    if (!sel.has(r.id)) { ids = new Set([r.id]); setSel(ids); }
    openMenu(ev, [...(ids.size === 1 ? [{ label: 'Edit Report…', icon: 'pencil', action: () => edit(r) }, '-'] : []),
      { label: ids.size === 1 ? 'Delete Report' : `Delete ${ids.size} Reports`, icon: 'trash', danger: true, action: () => del(ids) }]);
  };
  return html`<div class="col" style="gap:10px;flex:1;min-height:0">
    <div class="row"><span class="muted">Integrated report = history + interview + at least two tests (APPIC definition).</span><span class="spacer"></span>
      <button class="btn" onClick=${() => openSheet('report', { client: c })}>${Icon('plus')}Report Written…</button></div>
    ${one ? html`<div class="row"><span class="spacer"></span><button class="btn" onClick=${() => edit(one)}>${Icon('pencil')}Edit Report…</button></div>` : null}
    <div class="table-wrap" style="flex:1;min-height:0">
      ${reports.length ? html`<table class="t"><colgroup><col style="width:110px"/><col style="width:150px"/><col style="width:80px"/><col/><col/></colgroup>
        <thead><tr><th>Date</th><th>Type</th><th>Purpose</th><th>Instruments</th><th>Note</th></tr></thead>
        <tbody>${reports.map(r => html`<tr key=${r.id} class=${sel.has(r.id) ? 'sel' : ''} onMouseDown=${ev => {
            if (ev.button) return;
            if (ev.metaKey || ev.ctrlKey) { const n = new Set(sel); n.has(r.id) ? n.delete(r.id) : n.add(r.id); setSel(n); } else setSel(new Set([r.id]));
          }} onDblClick=${() => edit(r)} onContextMenu=${ev => menu(ev, r)}>
          <td>${Day.medium(r.date)}</td><td><${Pill} text=${r.reportType} color=${r.reportType === 'Integrated Report' ? CAT_COLOR.assessment : null}/></td>
          <td>${r.purpose}</td><td class="muted">${r.instruments || ''}</td><td class="muted">${r.note || ''}</td></tr>`)}</tbody></table>`
        : html`<${Empty} icon="doc" title="No reports" text="Record each assessment report once it's written."/>`}
    </div>
  </div>`;
}

SHEETS.report = function ReportSheet({ client: c, report }) {
  const V = S.vocab;
  const [date, setDate] = useState(report ? report.date : Day.today());
  const [type, setType] = useState(report ? report.reportType : 'Integrated Report');
  const [purpose, setPurpose] = useState(report ? report.purpose : 'Clinical');
  const [inst, setInst] = useState([]);
  const [note, setNote] = useState(report ? report.note || '' : '');
  useEffect(() => {
    (async () => {
      try {
        if (report) { setInst(await call('reportInstrumentIds', { id: report.id })); return; }
        setInst(await call('instrumentsUsed', { clientId: c.id }));
        const last = await call('lastEntry', { clientId: c.id });
        if (last && last.purpose) setPurpose(last.purpose);
      } catch { /* defaults */ }
    })();
  }, []);
  async function save() {
    const args = { date, reportType: type, purpose, note, instrumentIds: inst };
    const ok = report ? await run('updateReport', { id: report.id, ...args }) : await run('addReport', { clientId: c.id, ...args });
    if (ok !== undefined) closeSheet();
  }
  return html`<${Sheet} title=${report ? 'Edit Report' : 'Report Written'} sub=${`Client ${c.code}`} width=${600} onClose=${closeSheet}
    footer=${SheetFoot({ confirm: report ? 'Save Changes' : 'Add Report', onConfirm: save })}>
    <div class="form-grouped">${GBox({ children: [
      html`<${GRow} key="d" label="Date written"><${DateInput} value=${date} onChange=${setDate}/></${GRow}>`,
      html`<${GRow} key="t" label="Type"><${Seg} value=${type} onChange=${setType} options=${[...V.reportTypes].reverse().map(t => [t, t])}/></${GRow}>`,
      html`<${GRow} key="p" label="Purpose"><${Seg} value=${purpose} onChange=${setPurpose} options=${V.assessmentPurposes.map(p => [p, p])}/></${GRow}>`,
      html`<${GRow} key="i" label="Instruments" top><div class="chips" style="justify-content:flex-end;max-width:320px">${activeInstruments().map(i =>
        html`<${Chip} key=${i.id} text=${i.name} on=${inst.includes(i.id)} color=${CAT_COLOR.assessment} onClick=${() => setInst(inst.includes(i.id) ? inst.filter(x => x !== i.id) : [...inst, i.id])}/>`)}</div></${GRow}>`,
      html`<${GRow} key="n" label="Note"><${TextInput} value=${note} onInput=${setNote} placeholder="Optional"/></${GRow}>`] })}</div>
  </${Sheet}>`;
};

// ---------- toolbar ----------
export const clientsToolbar = () => html`<${Search} value=${S.clientsSearch || ''} placeholder="Search clients" onInput=${v => set({ clientsSearch: v })}/>
  <${MenuButton} title=${S.data.sites.length ? 'Add clients' : 'Add a site in Setup first'} items=${S.data.sites.length ? [
    { label: 'New Client…', icon: 'person', action: () => openSheet('client', {}) },
    { label: 'New Group, Family or Couple…', icon: 'people3', action: () => openSheet('group', {}) }, '-',
    { label: 'Batch Add Clients…', icon: 'import', action: () => openSheet('batchClients', {}) }] : [{ label: 'Add a site in Setup first', disabled: true, action: () => {} }]}>
    ${Icon('plus')}Add${Icon('down')}</${MenuButton}>`;
export const clientsSubtitle = null;
