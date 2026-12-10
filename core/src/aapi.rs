//! AAPI rollup: turns session-level entries into the AAPI categories.
//! Columns are hours and # distinct clients (or groups/families/couples) for
//! Doctoral, Terminal Masters and Total.

use crate::day;
use crate::error::Result;
use crate::model::Entry;
use crate::repo::{EntryFilter, Repo};
use crate::vocab::{self, HourCategory};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const COLUMNS: [(Option<&str>, &str); 3] =
    [(Some("Doctoral"), "Doctoral"), (Some("Terminal Masters"), "Terminal Masters"), (None, "Total")];

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Cell {
    pub hours: Option<f64>,
    pub count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub label: String,
    /// 0 = heading, 1 = item, 2 = sub-item
    pub level: u8,
    pub cells: BTreeMap<String, Cell>,
    pub show_hours: bool,
    pub show_count: bool,
    pub is_total: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub title: String,
    pub lines: Vec<Line>,
    pub count_label: String,
}

impl Section {
    fn new(title: &str) -> Section { Section { title: title.into(), lines: vec![], count_label: "# Clients".into() } }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Value { Text(String), Number(f64) }

impl Value {
    pub fn display(&self) -> String {
        match self { Value::Text(s) => s.clone(), Value::Number(n) => fmt(*n) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Table { pub headers: Vec<String>, pub rows: Vec<Vec<Value>> }

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Anticipated { pub internship_start: String, pub weeks_left: f64, pub window_weeks: f64, pub table: Table }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpecifyNote { pub date: String, pub activity: String, pub specify: String, pub degree: String, pub hours: f64 }

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub as_of: String,
    pub sections: Vec<Section>,
    pub demographics: Section,
    pub instruments: Table,
    pub sites: Table,
    pub anticipated: Anticipated,
    pub totals: BTreeMap<String, f64>,
    pub n_entries: usize,
    pub specify_notes: Vec<SpecifyNote>,
}

// MARK: helpers

/// Rounds half away from zero, like the Mac app.
pub fn round2(x: f64) -> f64 { (x * 100.0).round() / 100.0 }
pub fn round1(x: f64) -> f64 { (x * 10.0).round() / 10.0 }
pub fn hours(minutes: i64) -> f64 { round2(minutes as f64 / 60.0) }

/// APPIC: round the time spent on each activity up to the next 15 minutes (50 min → 1.00 h).
/// (AAPI Practicum Hours Tracking Guide, Sept 2026, "Practicum Hour Definition".)
pub fn credited(minutes: i64) -> i64 { if minutes <= 0 { 0 } else { (minutes + 14) / 15 * 15 } }
pub fn credited_entry(e: &Entry) -> Entry { let mut c = e.clone(); c.minutes = credited(e.minutes); c }

/// APPIC: only hours accrued through September 30 of the application year count.
pub fn cutoff(today: &str) -> String { format!("{}-09-30", day::year(today)) }

/// 1.5 → "1.5", 2.0 → "2", 0.8333 → "0.83"
pub fn fmt(x: f64) -> String {
    let r = round2(x);
    if r == r.round() { return format!("{}", r as i64); }
    let mut s = format!("{r:.2}");
    while s.ends_with('0') { s.pop(); }
    s
}

fn who(e: &Entry) -> Option<String> {
    if let Some(c) = e.client_id { return Some(format!("c{c}")); }
    e.group_id.map(|g| format!("g{g}"))
}

fn heading(label: &str) -> Line {
    Line { label: label.into(), level: 0, cells: BTreeMap::new(), show_hours: false, show_count: false, is_total: false }
}

type Key = fn(&Entry) -> Option<String>;

fn line(entries: &[Entry], label: &str, level: u8, is_total: bool, key: Option<Key>, pred: impl Fn(&Entry) -> bool) -> Line {
    let mut l = Line { label: label.into(), level, cells: BTreeMap::new(), show_hours: true, show_count: key.is_some(), is_total };
    for (deg, col) in COLUMNS {
        let es: Vec<&Entry> = entries.iter().filter(|e| pred(e) && deg.is_none_or(|d| e.degree == d)).collect();
        let mins: i64 = es.iter().map(|e| e.minutes).sum();
        let count = key.map(|k| es.iter().filter_map(|e| k(e)).collect::<HashSet<_>>().len() as i64);
        l.cells.insert(col.into(), Cell { hours: Some(hours(mins)), count });
    }
    l
}

// MARK: build

pub fn build(repo: &Repo, as_of: &str) -> Result<Summary> {
    // planned (unconfirmed) sessions never count
    let entries: Vec<Entry> = repo.query("SELECT * FROM entry_full WHERE date <= ? AND planned = 0 ORDER BY date", &[&as_of], Entry::from_row)?
        .iter().map(credited_entry).collect();          // AAPI hours: each activity rounded up to 15 minutes
    let es = &entries[..];
    let w: Option<Key> = Some(who);
    let act = |name: &'static str| move |e: &Entry| e.category == HourCategory::Intervention && e.activity == name;

    // Intervention
    let mut inter = Section::new("INTERVENTION");
    for (head, services) in vocab::INTERVENTION_SECTIONS {
        if services == [vocab::INDIVIDUAL_THERAPY] {
            inter.lines.push(heading(head));
            for age in vocab::CLIENT_AGES {
                inter.lines.push(line(es, age, 2, false, w, |e| act(vocab::INDIVIDUAL_THERAPY)(e) && e.age_group.as_deref() == Some(age)));
            }
            inter.lines.push(line(es, "Total Individual Therapy", 2, true, w, act(vocab::INDIVIDUAL_THERAPY)));
        } else if services == [vocab::CAREER_COUNSELING] {
            inter.lines.push(heading(head));
            for (label, ages) in vocab::CAREER_BUCKETS {
                inter.lines.push(line(es, label, 2, false, w, |e| {
                    act(vocab::CAREER_COUNSELING)(e) && ages.contains(&e.age_group.as_deref().unwrap_or("Unknown age"))
                }));
            }
        } else if services == [vocab::GROUP_COUNSELING] {
            inter.lines.push(heading(&format!("{head}  (# groups)")));
            for age in vocab::GROUP_AGES {
                inter.lines.push(line(es, age, 2, false, w, |e| {
                    act(vocab::GROUP_COUNSELING)(e) && e.age_group.as_deref().unwrap_or("Unknown age") == age
                }));
            }
        } else {
            inter.lines.push(heading(head));
            for s in services {
                let label = match *s {
                    vocab::FAMILY_THERAPY => "Family Therapy (# families)",
                    vocab::COUPLES_THERAPY => "Couples Therapy (# couples)",
                    other => other,
                };
                inter.lines.push(line(es, label, 2, false, w, act(s)));
            }
        }
    }
    inter.lines.push(line(es, "TOTAL INTERVENTION", 1, true, w, |e| e.category == HourCategory::Intervention));

    // Assessment
    let mut assess = Section::new("ASSESSMENT");
    let is_a = |e: &Entry| e.category == HourCategory::Assessment;
    assess.lines.push(heading("Test Administration (face-to-face hours)"));
    for t in vocab::ASSESSMENT_TYPES {
        assess.lines.push(line(es, t, 2, false, w, |e| is_a(e) && e.activity == t));
    }
    assess.lines.push(line(es, "Total Assessment", 2, true, w, is_a));
    assess.lines.push(heading("By purpose"));
    for p in vocab::ASSESSMENT_PURPOSES {
        assess.lines.push(line(es, p, 2, false, w, |e| is_a(e) && e.purpose.as_deref() == Some(p)));
    }
    let reports: Vec<_> = repo.reports(None)?.into_iter().filter(|r| r.date.as_str() <= as_of).collect();
    const UNAGED: &str = "Age not set — fix the client's age";
    for (rtype, head) in [(vocab::INTEGRATED_REPORT, "Integrated Psychological Reports (# reports)"),
                          ("Standard Report", "Other Psychological Reports (# reports)")] {
        assess.lines.push(heading(head));
        let any_unaged = reports.iter().any(|r| r.report_type == rtype && vocab::age_band(r.age_group.as_deref()).is_none());
        let mut bands = vec!["Adults", "Children/Adolescents"];
        if any_unaged { bands.push(UNAGED); }
        for band in bands {
            let mut l = Line { label: band.into(), level: 2, cells: BTreeMap::new(), show_hours: false, show_count: true, is_total: false };
            for (deg, col) in COLUMNS {
                let n = reports.iter().filter(|r| {
                    r.report_type == rtype && vocab::age_band(r.age_group.as_deref()).unwrap_or(UNAGED) == band
                        && deg.is_none_or(|d| r.degree == d)
                }).count() as i64;
                l.cells.insert(col.into(), Cell { hours: None, count: Some(n) });
            }
            assess.lines.push(l);
        }
    }

    // Supervision
    let mut sup = Section { count_label: String::new(), ..Section::new("SUPERVISION RECEIVED") };
    let is_s = |e: &Entry| e.category == HourCategory::Supervision;
    for stype in vocab::SUPERVISION_TYPES {
        sup.lines.push(heading(stype));
        for svt in vocab::SUPERVISOR_TYPES {
            sup.lines.push(line(es, vocab::supervisor_type_short(svt), 2, false, None, |e| {
                is_s(e) && e.activity == stype && e.supervisor_type.as_deref() == Some(svt)
            }));
        }
        sup.lines.push(line(es, &format!("Total {stype}"), 2, true, None, |e| is_s(e) && e.activity == stype));
    }
    sup.lines.push(line(es, "TOTAL SUPERVISION", 1, true, None, is_s));

    // Support
    let mut supp = Section { count_label: String::new(), ..Section::new("SUPPORT") };
    let is_p = |e: &Entry| e.category == HourCategory::Support;
    for a in vocab::SUPPORT_ACTIVITIES {
        supp.lines.push(line(es, a, 1, false, None, |e| is_p(e) && e.activity == a));
    }
    supp.lines.push(line(es, "TOTAL SUPPORT", 1, true, None, is_p));

    // Treatment settings
    let mut sett = Section::new("TREATMENT SETTINGS (face-to-face intervention + assessment hours)");
    let direct = |e: &Entry| e.category == HourCategory::Intervention || e.category == HourCategory::Assessment;
    for st in vocab::SETTING_TYPES {
        sett.lines.push(line(es, st, 1, false, w, |e| direct(e) && e.setting_type == st));
    }

    // Modality
    let mut modality = Section { count_label: String::new(), ..Section::new("MODALITY (hours)") };
    for cat in HourCategory::ALL {
        modality.lines.push(heading(cat.label()));
        for m in vocab::MODALITIES {
            modality.lines.push(line(es, m, 2, false, None, |e| e.category == cat && e.modality == m));
        }
    }

    // Totals
    let mut tot = Section::new("TOTALS");
    tot.lines = vec![
        line(es, "Intervention", 1, false, w, |e| e.category == HourCategory::Intervention),
        line(es, "Assessment", 1, false, w, is_a),
        line(es, "Direct contact (intervention + assessment)", 1, true, w, direct),
        line(es, "Supervision", 1, false, None, is_s),
        line(es, "Support", 1, false, None, is_p),
        line(es, "GRAND TOTAL", 1, true, None, |_| true),
    ];
    let mut totals = BTreeMap::new();
    for cat in HourCategory::ALL {
        totals.insert(cat.raw().to_string(), hours(es.iter().filter(|e| e.category == cat).map(|e| e.minutes).sum()));
    }
    totals.insert("total".into(), hours(es.iter().map(|e| e.minutes).sum()));

    Ok(Summary {
        as_of: as_of.into(),
        sections: vec![tot, inter, assess, sup, supp, sett, modality],
        demographics: demographics(repo, es)?,
        instruments: instruments(repo, as_of)?,
        sites: sites(repo, es)?,
        anticipated: anticipated(repo, es, as_of, 12),
        totals,
        n_entries: es.len(),
        specify_notes: es.iter().filter(|e| vocab::needs_specify(&e.activity)).map(|e| SpecifyNote {
            date: e.date.clone(), activity: e.activity.clone(), specify: e.specify.clone().unwrap_or_default(),
            degree: e.degree.clone(), hours: hours(e.minutes),
        }).collect(),
    })
}

// MARK: demographics — # clients seen (≥1 intervention or assessment entry)

/// One person in the demographic counts: an individual client, or a member of a group,
/// family or couple. APPIC counts each member as a separate client.
struct Person {
    race: Option<String>,
    gender: Option<String>,
    orientation: Option<String>,
    disabilities: Vec<String>,
    degree: String,
}

fn people_seen(repo: &Repo, entries: &[Entry]) -> Result<Vec<Person>> {
    let direct: Vec<&Entry> = entries.iter()
        .filter(|e| e.category == HourCategory::Intervention || e.category == HourCategory::Assessment)
        .collect();
    let client_ids: HashSet<i64> = direct.iter().filter_map(|e| e.client_id).collect();
    let group_ids: HashSet<i64> = direct.iter().filter_map(|e| e.group_id).collect();
    let mut people: Vec<Person> = repo.clients(false)?.into_iter().filter(|c| client_ids.contains(&c.id))
        .map(|c| Person { race: c.race, gender: c.gender, orientation: c.orientation,
                          disabilities: c.disabilities, degree: c.degree })
        .collect();
    // a member counts once their group has been seen, in the column of the group's site
    let degrees: HashMap<i64, String> = repo.groups(false)?.into_iter().filter(|g| group_ids.contains(&g.id))
        .map(|g| (g.id, g.degree)).collect();
    people.extend(repo.members(None)?.into_iter().filter_map(|m| {
        degrees.get(&m.group_id).map(|d| Person { race: m.race, gender: m.gender, orientation: m.orientation,
                                                  disabilities: m.disabilities, degree: d.clone() })
    }));
    Ok(people)
}

fn demographics(repo: &Repo, entries: &[Entry]) -> Result<Section> {
    let people = people_seen(repo, entries)?;
    let mut sec = Section::new("CLIENT DEMOGRAPHICS (# clients seen)");

    let count_line = |label: &str, pred: &dyn Fn(&Person) -> bool| {
        let mut l = Line { label: label.into(), level: 2, cells: BTreeMap::new(), show_hours: false, show_count: true, is_total: false };
        for (deg, col) in COLUMNS {
            let n = people.iter().filter(|c| pred(c) && deg.is_none_or(|d| c.degree == d)).count() as i64;
            l.cells.insert(col.into(), Cell { hours: None, count: Some(n) });
        }
        l
    };
    type Field = fn(&Person) -> Option<&str>;
    let fields: [(&str, Field, &[&str]); 3] = [
        ("Race / Ethnicity", |c| c.race.as_deref(), &vocab::RACES),
        ("Gender", |c| c.gender.as_deref(), &vocab::GENDERS),
        ("Sexual Orientation", |c| c.orientation.as_deref(), &vocab::ORIENTATIONS),
    ];
    for (head, get, values) in fields {
        sec.lines.push(heading(head));
        for v in values { sec.lines.push(count_line(v, &|c| get(c) == Some(*v))); }
        sec.lines.push(count_line("(not recorded)", &|c| get(c).unwrap_or("").is_empty()));
    }
    sec.lines.push(heading("Disabilities"));
    for d in vocab::DISABILITIES { sec.lines.push(count_line(d, &|c| c.disabilities.iter().any(|x| x == d))); }
    let mut total = count_line("Total clients seen", &|_| true);
    total.is_total = true;
    sec.lines.push(total);
    Ok(sec)
}

// MARK: instruments

fn instruments(repo: &Repo, as_of: &str) -> Result<Table> {
    let mut headers = vec!["Instrument".to_string()];
    for p in vocab::ASSESSMENT_PURPOSES {
        for band in ["Adults", "Children/Adolescents"] { headers.push(format!("{p} – {band}")); }
    }
    headers.extend(["Unknown age", "Total administered", "Reports using it", "Integrated reports using it"].map(String::from));
    let mut rows = vec![];
    for inst in repo.instruments(false)? {
        let adm: Vec<(Option<String>, Option<String>)> = repo.query("
            SELECT e.purpose, c.age_group FROM entry_instrument ei JOIN entry e ON e.id=ei.entry_id
            JOIN client c ON c.id=e.client_id WHERE ei.instrument_id=? AND e.date<=? AND e.planned=0",
            &[&inst.id, &as_of], |r| (crate::model::col_str(r, "purpose"), crate::model::col_str(r, "age_group")))?;
        let reps: Vec<Option<String>> = repo.query("
            SELECT r.report_type FROM report_instrument ri JOIN report r ON r.id=ri.report_id
            WHERE ri.instrument_id=? AND r.date<=?", &[&inst.id, &as_of], |r| crate::model::col_str(r, "report_type"))?;
        let mut row = vec![Value::Text(inst.name.clone())];
        for p in vocab::ASSESSMENT_PURPOSES {
            for band in ["Adults", "Children/Adolescents"] {
                row.push(Value::Number(adm.iter().filter(|(pp, a)| pp.as_deref() == Some(p)
                    && vocab::age_band(a.as_deref()) == Some(band)).count() as f64));
            }
        }
        row.push(Value::Number(adm.iter().filter(|(_, a)| vocab::age_band(a.as_deref()).is_none()).count() as f64));
        row.push(Value::Number(adm.len() as f64));
        row.push(Value::Number(reps.len() as f64));
        row.push(Value::Number(reps.iter().filter(|t| t.as_deref() == Some(vocab::INTEGRATED_REPORT)).count() as f64));
        if !adm.is_empty() || !reps.is_empty() { rows.push(row); }
    }
    Ok(Table { headers, rows })
}

// MARK: sites

fn sites(repo: &Repo, entries: &[Entry]) -> Result<Table> {
    let mut sups: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for s in repo.supervisors(false)? {
        if let Some(sid) = s.site_id { sups.entry(sid).or_default().push(s.name.clone()); }
    }
    for e in entries {
        if let Some(name) = &e.supervisor_name {
            let list = sups.entry(e.site_id).or_default();
            if !list.contains(name) { list.push(name.clone()); }
        }
    }
    let mut headers: Vec<String> = ["Site", "Setting type", "Degree", "Start", "End"].map(String::from).to_vec();
    headers.extend(HourCategory::ALL.iter().map(|c| format!("{} hrs", c.label())));
    headers.extend(["Total hrs", "# Clients", "Supervisors"].map(String::from));
    let mut rows = vec![];
    for s in repo.sites(false)? {
        let es: Vec<&Entry> = entries.iter().filter(|e| e.site_id == s.id).collect();
        let mut row = vec![Value::Text(s.name.clone()), Value::Text(s.setting_type.clone()), Value::Text(s.degree_program.clone()),
                           Value::Text(s.start_date.clone().unwrap_or_default()), Value::Text(s.end_date.clone().unwrap_or_default())];
        for cat in HourCategory::ALL {
            row.push(Value::Number(hours(es.iter().filter(|e| e.category == cat).map(|e| e.minutes).sum())));
        }
        row.push(Value::Number(hours(es.iter().map(|e| e.minutes).sum())));
        row.push(Value::Number(es.iter().filter_map(|e| e.client_id).collect::<HashSet<_>>().len() as f64));
        row.push(Value::Text(sups.get(&s.id).map(|v| v.join(", ")).unwrap_or_default()));
        rows.push(row);
    }
    Ok(Table { headers, rows })
}

// MARK: anticipated

fn anticipated(repo: &Repo, entries: &[Entry], as_of: &str, window_weeks: i64) -> Anticipated {
    let start = repo.internship_start(&day::today());
    let weeks_left = (day::between(as_of, &start) as f64 / 7.0).max(0.0);
    let first = entries.iter().map(|e| e.date.as_str()).min().unwrap_or(as_of).to_string();
    let window_start = std::cmp::max(first, day::add(as_of, -7 * window_weeks));
    let span = ((day::between(&window_start, as_of) + 1) as f64 / 7.0).max(1.0);
    let mut rows = vec![];
    for cat in HourCategory::ALL {
        let recent: i64 = entries.iter().filter(|e| e.category == cat && e.date >= window_start).map(|e| e.minutes).sum();
        let current = hours(entries.iter().filter(|e| e.category == cat).map(|e| e.minutes).sum());
        let weekly = recent as f64 / 60.0 / span;
        let projected = round1(weekly * weeks_left);
        rows.push(vec![Value::Text(cat.label().into()), Value::Number(current), Value::Number(round2(weekly)),
                       Value::Number(projected), Value::Number(round1(current + projected))]);
    }
    Anticipated {
        internship_start: start, weeks_left: round1(weeks_left), window_weeks: round1(span),
        table: Table {
            headers: ["Category", "Hours to date", "Avg hrs/week (recent)", "Projected additional", "Projected at internship start"]
                .map(String::from).to_vec(),
            rows,
        },
    }
}

// MARK: weekly series for charts (not in the export)

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeekPoint { pub week_start: String, pub category: HourCategory, pub hours: f64 }

pub fn weekly_recent(repo: &Repo, weeks: i64, as_of: &str) -> Result<Vec<WeekPoint>> {
    let this_monday = day::add(as_of, -day::weekday(as_of));
    weekly(repo, &day::add(&this_monday, -7 * (weeks - 1)), as_of)
}

/// Hours per Monday-starting week for sessions dated `from`…`to` (planned ones excluded).
pub fn weekly(repo: &Repo, from: &str, to: &str) -> Result<Vec<WeekPoint>> {
    if from > to { return Ok(vec![]); }
    let first = day::add(from, -day::weekday(from));
    let entries: Vec<Entry> = repo.entries(&EntryFilter::range(from, to))?.into_iter().filter(|e| !e.planned).collect();
    let mut out = vec![];
    let mut ws = first;
    while ws.as_str() <= to {
        let we = day::add(&ws, 6);
        for cat in HourCategory::ALL {
            let mins: i64 = entries.iter().filter(|e| e.category == cat && e.date >= ws && e.date <= we).map(|e| e.minutes).sum();
            out.push(WeekPoint { week_start: ws.clone(), category: cat, hours: mins as f64 / 60.0 });
        }
        ws = day::add(&ws, 7);
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AveragePoint { pub week_start: String, pub average: f64 }

/// Running (cumulative) average hours/week for the given categories, plus the overall
/// average for the whole range. Weeks are measured in days/7 from `from`, so partial
/// first/last weeks aren't over-counted.
pub fn running_average(points: &[WeekPoint], categories: &[HourCategory], from: &str, to: &str) -> (Vec<AveragePoint>, f64) {
    let mut weeks: Vec<&str> = points.iter().map(|p| p.week_start.as_str()).collect::<HashSet<_>>().into_iter().collect();
    weeks.sort();
    let mut cumulative = 0.0;
    let mut out = vec![];
    for ws in weeks {
        cumulative += points.iter().filter(|p| p.week_start == ws && categories.contains(&p.category)).map(|p| p.hours).sum::<f64>();
        let end = std::cmp::min(day::add(ws, 6), to.to_string());
        let elapsed = ((day::between(from, &end) + 1) as f64 / 7.0).max(1.0);
        out.push(AveragePoint { week_start: ws.into(), average: cumulative / elapsed });
    }
    let span = ((day::between(from, to) + 1) as f64 / 7.0).max(1.0);
    (out, cumulative / span)
}
