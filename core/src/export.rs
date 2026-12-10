//! Excel export: every sheet as plain values (no formulas). Same sheets, cells and styles as the Mac app.

use crate::aapi::{self, Section, Summary, Value};
use crate::error::Result;
use crate::model::{Client, ClientGroup, Entry};
use crate::repo::{EntryFilter, Repo};
use crate::semester;
use crate::vocab::{self, HourCategory};
use crate::xlsx::{XSheet, XStyle, XValue, XWorkbook};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn default_name(as_of: &str) -> String { format!("Clinical Hours Tracker {as_of}.xlsx") }

fn table(ws: &mut XSheet, headers: &[&str], rows: Vec<Vec<XValue>>, fixed: &[(u32, f64)]) {
    for (i, h) in headers.iter().enumerate() { ws.set(1, i as u32 + 1, XValue::Text(h.to_string()), XStyle::Header); }
    let n = rows.len();
    for r in rows { ws.append(r, XStyle::Normal); }
    ws.freeze = Some((2, 1));
    if n > 0 { ws.auto_filter = Some(format!("A1:{}{}", XSheet::col_name(headers.len() as u32), n + 1)); }
    ws.autosize(60.0, fixed);
}

fn x(v: &Value) -> XValue {
    match v { Value::Text(s) => XValue::Text(s.clone()), Value::Number(n) => XValue::Number(*n) }
}

fn t(s: &Option<String>) -> XValue { XValue::Text(s.clone().unwrap_or_default()) }
fn tx(s: &str) -> XValue { XValue::Text(s.to_string()) }
fn num(n: f64) -> XValue { XValue::Number(n) }
fn hrs(minutes: i64) -> XValue { XValue::Number(aapi::round2(minutes as f64 / 60.0)) }

fn summary_sheet(ws: &mut XSheet, s: &Summary, sections: &[&Section], title: &str) {
    ws.set(1, 1, tx(title), XStyle::Title);
    ws.set(2, 1, XValue::Text(format!("As of {}  ·  {} entries", s.as_of, s.n_entries)), XStyle::Normal);
    let cols: Vec<&str> = aapi::COLUMNS.iter().map(|c| c.1).collect();
    let mut r = 4;
    for sec in sections {
        let mut heads = vec![sec.title.clone()];
        for c in &cols {
            heads.push(format!("{c} hours"));
            heads.push(format!("{c} {}", sec.count_label).trim_matches(|ch: char| ch.is_whitespace() && ch != '\n').to_string());
        }
        for (i, h) in heads.iter().enumerate() { ws.set(r, i as u32 + 1, tx(h), XStyle::Header); }
        r += 1;
        for line in &sec.lines {
            let indent = "    ".repeat((line.level as usize).saturating_sub(1));
            if line.level == 0 {
                ws.set(r, 1, XValue::Text(indent + &line.label), XStyle::Section);
                for i in 2..=heads.len() { ws.set(r, i as u32, XValue::Empty, XStyle::Section); }
            } else {
                let st = if line.is_total { XStyle::Total } else { XStyle::Normal };
                ws.set(r, 1, XValue::Text(indent + &line.label), st);
                for (j, c) in cols.iter().enumerate() {
                    let cell = line.cells.get(*c).cloned().unwrap_or_default();
                    let j = j as u32;
                    match (line.show_hours, cell.hours) {
                        (true, Some(h)) => ws.set(r, 2 + 2 * j, num(h), st),
                        _ if line.is_total => ws.set(r, 2 + 2 * j, XValue::Empty, st),
                        _ => {}
                    }
                    match (line.show_count, cell.count) {
                        (true, Some(n)) => ws.set(r, 3 + 2 * j, num(n as f64), st),
                        _ if line.is_total => ws.set(r, 3 + 2 * j, XValue::Empty, st),
                        _ => {}
                    }
                }
            }
            r += 1;
        }
        r += 1;
    }
    ws.width(1, 70.0);
    for i in 2..=7 { ws.width(i, 14.0); }
    ws.freeze = Some((4, 2));
}

/// Clients as they stood on `as_of`: session counts, hours and last-seen from `entries` (already cut off),
/// closure only if it happened by then; clients first seen later are left out.
pub fn clients_as_of(repo: &Repo, entries: &[Entry], as_of: &str) -> Result<Vec<Client>> {
    let mut by: HashMap<i64, Vec<&Entry>> = HashMap::new();
    for e in entries { if let Some(c) = e.client_id { by.entry(c).or_default().push(e); } }
    Ok(repo.clients(false)?.into_iter().filter_map(|mut c| {
        let es = by.get(&c.id).cloned().unwrap_or_default();
        if es.is_empty() && (c.n_sessions > 0 || c.opened_on.as_deref().unwrap_or("") > as_of) { return None; }
        c.n_sessions = es.len() as i64;
        c.minutes = es.iter().map(|e| e.minutes).sum();
        c.last_seen = es.iter().map(|e| e.date.clone()).max();
        if c.closed_on.as_deref().is_some_and(|d| d > as_of) { c.closed_on = None; c.closure_note = None; }
        Some(c)
    }).collect())
}

pub fn groups_as_of(repo: &Repo, entries: &[Entry], as_of: &str) -> Result<Vec<ClientGroup>> {
    let mut by: HashMap<i64, Vec<&Entry>> = HashMap::new();
    for e in entries { if let Some(g) = e.group_id { by.entry(g).or_default().push(e); } }
    Ok(repo.groups(false)?.into_iter().filter_map(|mut g| {
        let es = by.get(&g.id).cloned().unwrap_or_default();
        if es.is_empty() && g.n_sessions > 0 { return None; }
        g.n_sessions = es.len() as i64;
        g.minutes = es.iter().map(|e| e.minutes).sum();
        g.last_seen = es.iter().map(|e| e.date.clone()).max();
        if g.closed_on.as_deref().is_some_and(|d| d > as_of) { g.closed_on = None; g.closure_note = None; }
        Some(g)
    }).collect())
}

pub fn build(repo: &Repo, as_of: &str) -> Result<XWorkbook> {
    let s = aapi::build(repo, as_of)?;
    let mut wb = XWorkbook::new();

    let secs: Vec<&Section> = s.sections.iter().collect();
    summary_sheet(wb.add("AAPI Summary"), &s, &secs, "APPIC CLINICAL HOURS — AAPI SUMMARY");
    summary_sheet(wb.add("Demographics"), &s, &[&s.demographics], "CLIENT DEMOGRAPHICS (# clients seen in intervention/assessment)");

    let inst = wb.add("Instruments");
    if s.instruments.rows.is_empty() {
        table(inst, &["Instrument", "Total administered", "Reports using it"], vec![], &[]);
    } else {
        let h: Vec<&str> = s.instruments.headers.iter().map(String::as_str).collect();
        table(inst, &h, s.instruments.rows.iter().map(|r| r.iter().map(x).collect()).collect(), &[]);
    }

    let sites = wb.add("Sites");
    if !s.sites.rows.is_empty() {
        let h: Vec<&str> = s.sites.headers.iter().map(String::as_str).collect();
        table(sites, &h, s.sites.rows.iter().map(|r| r.iter().map(x).collect()).collect(), &[]);
    }

    let ant = wb.add("Anticipated");
    let a = &s.anticipated;
    ant.set(1, 1, XValue::Text(format!("Projection from {} to internship start {} ({} weeks), using the average of the last {} weeks. Adjust for breaks before entering in the AAPI.",
        s.as_of, a.internship_start, aapi::fmt(a.weeks_left), aapi::fmt(a.window_weeks))), XStyle::Normal);
    for (i, h) in a.table.headers.iter().enumerate() { ant.set(3, i as u32 + 1, tx(h), XStyle::Header); }
    for row in &a.table.rows { ant.append(row.iter().map(x).collect(), XStyle::Normal); }
    ant.autosize(60.0, &[(1, 24.0)]);

    table(wb.add("Specify"), &["Date", "Category", "Description", "Hours", "Degree"],
          s.specify_notes.iter().map(|n| vec![tx(&n.date), tx(&n.activity), tx(&n.specify), num(n.hours), tx(&n.degree)]).collect(), &[]);

    // raw data
    let mut entries: Vec<Entry> = repo.entries(&EntryFilter::until(&s.as_of))?.into_iter().filter(|e| !e.planned).collect();
    entries.reverse();
    table(wb.add("Sessions"), &["Date", "Category", "Clinical Setting", "Setting Type", "Degree", "Service / Activity",
                                "Client / Group", "Client Age", "Hours", "Minutes", "Modality", "Purpose", "Instruments",
                                "Supervisor", "Supervisor Type", "Specify", "Note"],
          entries.iter().map(|e| vec![
              XValue::Date(e.date.clone()), tx(e.category.label()), tx(&e.site_name), tx(&e.setting_type),
              tx(&e.degree), tx(&e.activity), XValue::Text(e.client_code.clone().or_else(|| e.group_name.clone()).unwrap_or_default()),
              t(&e.age_group), hrs(aapi::credited(e.minutes)), num(e.minutes as f64),
              tx(&e.modality), t(&e.purpose), t(&e.instruments), t(&e.supervisor_name),
              t(&e.supervisor_type), t(&e.specify), t(&e.note),
          ]).collect(), &[(6, 45.0), (15, 40.0), (17, 40.0)]);

    // Everything below counts only sessions on or before the As of date, like the sheets above.
    let sems: Vec<_> = semester::semesters(repo, Some(&s.as_of))?.into_iter().filter(|m| m.sessions > 0).collect();
    table(wb.add("Semesters"), &["Semester", "Starts", "Ends", "Supervisor", "Intervention", "Assessment",
                                 "Supervision", "Support", "Direct Contact", "Total Hours", "# Sessions"],
          sems.iter().map(|m| vec![
              tx(&m.name), XValue::Date(m.start.clone()), m.end.clone().map(XValue::Date).unwrap_or_else(|| tx("")), t(&m.supervisor_name),
              hrs(m.minutes_in(HourCategory::Intervention)), hrs(m.minutes_in(HourCategory::Assessment)),
              hrs(m.minutes_in(HourCategory::Supervision)), hrs(m.minutes_in(HourCategory::Support)),
              hrs(m.direct_minutes()), hrs(m.minutes), num(m.sessions as f64),
          ]).collect(), &[]);

    table(wb.add("Clients"), &["Client ID / Pseudonym", "Client Type", "Clinical Setting", "Degree", "Client Age",
                               "Race / Ethnicity", "Gender", "Sexual Orientation", "Disabilities",
                               "Opened", "Closed", "Closure note", "# Sessions", "Hours", "Last seen", "Notes"],
          clients_as_of(repo, &entries, &s.as_of)?.iter().map(|c| vec![
              tx(&c.code), tx(c.kind.label()), tx(&c.site_name), tx(&c.degree), tx(&c.age_group), t(&c.race), t(&c.gender),
              t(&c.orientation), XValue::Text(c.disabilities.join("; ")), t(&c.opened_on), t(&c.closed_on),
              t(&c.closure_note), num(c.n_sessions as f64), hrs(c.minutes), t(&c.last_seen), t(&c.notes),
          ]).collect(), &[]);

    table(wb.add("Groups"), &["Group / Family / Couple", "Type", "Clinical Setting", "Degree", "Age",
                              "Closed", "# Sessions", "Hours", "Last seen"],
          groups_as_of(repo, &entries, &s.as_of)?.iter().map(|g| vec![
              tx(&g.name), tx(&g.group_type), tx(&g.site_name), tx(&g.degree), t(&g.age_group),
              t(&g.closed_on), num(g.n_sessions as f64), hrs(g.minutes), t(&g.last_seen),
          ]).collect(), &[]);

    table(wb.add("Reports"), &["Date", "Client", "Report Type", "Purpose", "Age Group", "Degree", "Instruments", "Note"],
          repo.reports(None)?.iter().filter(|r| r.date <= s.as_of).map(|r| vec![
              tx(&r.date), tx(&r.client_code), tx(&r.report_type), tx(&r.purpose),
              tx(vocab::age_band(r.age_group.as_deref()).unwrap_or("Unknown")), tx(&r.degree), t(&r.instruments), t(&r.note),
          ]).collect(), &[]);

    table(wb.add("Supervisors"), &["Name", "Supervisor Type", "Site"],
          repo.supervisors(false)?.iter().map(|v| vec![tx(&v.name), tx(&v.supervisor_type), t(&v.site_name)]).collect(), &[]);

    table(wb.add("Settings"), &["Clinical Setting Name", "Setting Type", "Degree Program", "Start", "End"],
          repo.sites(false)?.iter().map(|v| vec![tx(&v.name), tx(&v.setting_type), tx(&v.degree_program),
                                                 t(&v.start_date), t(&v.end_date)]).collect(), &[]);
    Ok(wb)
}

pub fn workbook(repo: &Repo, path: &Path, as_of: &str) -> Result<PathBuf> {
    build(repo, as_of)?.save(path)?;
    Ok(path.to_path_buf())
}
