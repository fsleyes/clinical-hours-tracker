use crate::day;
use crate::vocab::{self, HourCategory};
use rusqlite::types::ValueRef;
use rusqlite::Row;
use serde::{Deserialize, Serialize};

// MARK: row helpers — a missing column or SQL NULL reads as None (like the Swift Row type)

pub fn col_str(r: &Row, name: &str) -> Option<String> {
    match r.get_ref(name).ok()? {
        ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Integer(i) => Some(i.to_string()),
        _ => None,
    }
}

pub fn col_int(r: &Row, name: &str) -> Option<i64> {
    match r.get_ref(name).ok()? {
        ValueRef::Integer(i) => Some(i),
        ValueRef::Real(f) => Some(f as i64),
        _ => None,
    }
}

pub fn col_bool(r: &Row, name: &str) -> bool { col_int(r, name).unwrap_or(0) != 0 }

fn s(r: &Row, n: &str) -> String { col_str(r, n).unwrap_or_default() }

// MARK: records

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub id: i64,
    pub name: String,
    pub setting_type: String,
    pub degree_program: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub notes: Option<String>,
    pub active: bool,
}

impl Site {
    pub fn from_row(r: &Row) -> Site {
        Site {
            id: col_int(r, "id").unwrap_or(0), name: s(r, "name"), setting_type: s(r, "setting_type"),
            degree_program: s(r, "degree_program"), start_date: col_str(r, "start_date"),
            end_date: col_str(r, "end_date"), notes: col_str(r, "notes"), active: col_bool(r, "active"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Supervisor {
    pub id: i64,
    pub name: String,
    pub supervisor_type: String,
    pub site_id: Option<i64>,
    pub site_name: Option<String>,
    pub active: bool,
    // supervision received from them (counted sessions only)
    pub n_sessions: i64,
    pub minutes: i64,
    pub individual_minutes: i64,
    pub group_minutes: i64,
    pub last_seen: Option<String>,
    pub n_planned: i64,
    pub short_type: String,
}

impl Supervisor {
    pub fn from_row(r: &Row) -> Supervisor {
        let t = s(r, "supervisor_type");
        Supervisor {
            id: col_int(r, "id").unwrap_or(0), name: s(r, "name"), short_type: vocab::supervisor_type_short(&t).to_string(),
            supervisor_type: t, site_id: col_int(r, "site_id"), site_name: col_str(r, "site_name"),
            active: col_bool(r, "active"), n_sessions: col_int(r, "n_sessions").unwrap_or(0),
            minutes: col_int(r, "minutes").unwrap_or(0),
            individual_minutes: col_int(r, "individual_minutes").unwrap_or(0),
            group_minutes: col_int(r, "group_minutes").unwrap_or(0), last_seen: col_str(r, "last_seen"),
            n_planned: col_int(r, "n_planned").unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ClientKind { #[default] Therapy, Assessment }

impl ClientKind {
    pub fn raw(self) -> &'static str { if self == ClientKind::Therapy { "therapy" } else { "assessment" } }
    pub fn label(self) -> &'static str { if self == ClientKind::Therapy { "Therapy" } else { "Assessment" } }
    pub fn from_raw(s: &str) -> Option<ClientKind> {
        match s { "therapy" => Some(ClientKind::Therapy), "assessment" => Some(ClientKind::Assessment), _ => None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub id: i64,
    pub code: String,
    pub site_id: i64,
    pub site_name: String,
    pub degree: String,
    pub age_group: String,
    pub race: Option<String>,
    pub gender: Option<String>,
    pub orientation: Option<String>,
    pub notes: Option<String>,
    pub opened_on: Option<String>,
    pub closed_on: Option<String>,
    pub closure_note: Option<String>,
    pub disabilities: Vec<String>,
    pub n_sessions: i64,
    pub minutes: i64,
    pub last_seen: Option<String>,
    pub n_planned: i64,
    /// Type picked when the client was added (used until they have sessions).
    pub designated_kind: ClientKind,
    /// Any therapy (intervention) session → therapy; only assessment sessions → assessment;
    /// no sessions yet → the designated type.
    pub kind: ClientKind,
}

impl Client {
    pub fn is_closed(&self) -> bool { self.closed_on.is_some() }
    pub fn from_row(r: &Row) -> Client {
        let designated = col_str(r, "kind").and_then(|k| ClientKind::from_raw(&k)).unwrap_or_default();
        Client {
            id: col_int(r, "id").unwrap_or(0), code: s(r, "code"), site_id: col_int(r, "site_id").unwrap_or(0),
            site_name: s(r, "site_name"), degree: s(r, "degree"), age_group: s(r, "age_group"),
            race: col_str(r, "race"), gender: col_str(r, "gender"), orientation: col_str(r, "orientation"),
            notes: col_str(r, "notes"), opened_on: col_str(r, "opened_on"), closed_on: col_str(r, "closed_on"),
            closure_note: col_str(r, "closure_note"),
            disabilities: s(r, "disabilities").split("; ").filter(|d| !d.is_empty()).map(String::from).collect(),
            n_sessions: col_int(r, "n_sessions").unwrap_or(0), minutes: col_int(r, "minutes").unwrap_or(0),
            last_seen: col_str(r, "last_seen"), n_planned: col_int(r, "n_planned").unwrap_or(0),
            designated_kind: designated,
            kind: col_str(r, "effective_kind").and_then(|k| ClientKind::from_raw(&k)).unwrap_or(designated),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientGroup {
    pub id: i64,
    pub name: String,
    pub group_type: String,
    pub site_id: i64,
    pub site_name: String,
    pub degree: String,
    pub age_group: Option<String>,
    pub notes: Option<String>,
    pub closed_on: Option<String>,
    pub closure_note: Option<String>,
    pub n_sessions: i64,
    pub minutes: i64,
    pub last_seen: Option<String>,
    pub n_planned: i64,
    pub short_type: String,
}

impl ClientGroup {
    pub fn is_closed(&self) -> bool { self.closed_on.is_some() }
    pub fn from_row(r: &Row) -> ClientGroup {
        let gt = s(r, "group_type");
        let short = match gt.as_str() {
            "Group Therapy" => "group", "Family Therapy" => "family", "Couples Therapy" => "couple", o => o,
        }.to_string();
        ClientGroup {
            id: col_int(r, "id").unwrap_or(0), name: s(r, "name"), group_type: gt, short_type: short,
            site_id: col_int(r, "site_id").unwrap_or(0), site_name: s(r, "site_name"), degree: s(r, "degree"),
            age_group: col_str(r, "age_group"), notes: col_str(r, "notes"), closed_on: col_str(r, "closed_on"),
            closure_note: col_str(r, "closure_note"), n_sessions: col_int(r, "n_sessions").unwrap_or(0),
            minutes: col_int(r, "minutes").unwrap_or(0), last_seen: col_str(r, "last_seen"),
            n_planned: col_int(r, "n_planned").unwrap_or(0),
        }
    }
}

/// Someone in a group, family or couple. Not a client of their own; counted in AAPI demographics.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMember {
    pub id: i64,
    pub group_id: i64,
    pub initials: String,
    pub age_group: Option<String>,
    pub race: Option<String>,
    pub gender: Option<String>,
    pub orientation: Option<String>,
    pub disabilities: Vec<String>,
    pub notes: Option<String>,
}

impl GroupMember {
    pub fn from_row(r: &Row) -> GroupMember {
        GroupMember {
            id: col_int(r, "id").unwrap_or(0), group_id: col_int(r, "group_id").unwrap_or(0), initials: s(r, "initials"),
            age_group: col_str(r, "age_group"), race: col_str(r, "race"), gender: col_str(r, "gender"),
            orientation: col_str(r, "orientation"), notes: col_str(r, "notes"),
            disabilities: s(r, "disabilities").split("; ").filter(|d| !d.is_empty()).map(String::from).collect(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GroupMemberInput {
    pub initials: String,
    pub age_group: Option<String>,
    pub race: Option<String>,
    pub gender: Option<String>,
    pub orientation: Option<String>,
    pub disabilities: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Instrument { pub id: i64, pub name: String, pub active: bool }

impl Instrument {
    pub fn from_row(r: &Row) -> Instrument {
        Instrument { id: col_int(r, "id").unwrap_or(0), name: s(r, "name"), active: col_bool(r, "active") }
    }
}

/// A logged entry with everything derived (the `entry_full` view).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub date: String,
    pub site_id: i64,
    pub category: HourCategory,
    pub activity: String,
    pub minutes: i64,
    pub modality: String,
    pub client_id: Option<i64>,
    pub group_id: Option<i64>,
    pub supervisor_id: Option<i64>,
    pub purpose: Option<String>,
    pub specify: Option<String>,
    pub note: Option<String>,
    pub slot_id: Option<i64>,
    pub site_name: String,
    pub setting_type: String,
    pub degree: String,
    pub client_code: Option<String>,
    pub group_name: Option<String>,
    pub group_type: Option<String>,
    pub age_group: Option<String>,
    pub supervisor_name: Option<String>,
    pub supervisor_type: Option<String>,
    pub instruments: Option<String>,
    pub batch_id: Option<String>,
    pub batch_size: i64,
    /// Dated in the future (or not yet confirmed) — doesn't count toward any totals.
    pub planned: bool,
    pub who: String,
}

impl Entry {
    pub fn is_batched(&self) -> bool { self.batch_id.is_some() && self.batch_size > 1 }
    pub fn hours(&self) -> f64 { self.minutes as f64 / 60.0 }

    pub fn from_row(r: &Row) -> Entry {
        let client_code = col_str(r, "client_code");
        let group_name = col_str(r, "group_name");
        let supervisor_name = col_str(r, "supervisor_name");
        let who = client_code.clone().or_else(|| group_name.clone()).or_else(|| supervisor_name.clone()).unwrap_or_default();
        Entry {
            id: col_int(r, "id").unwrap_or(0), date: s(r, "date"), site_id: col_int(r, "site_id").unwrap_or(0),
            category: col_str(r, "category").and_then(|c| HourCategory::from_raw(&c)).unwrap_or(HourCategory::Intervention),
            activity: s(r, "activity"), minutes: col_int(r, "minutes").unwrap_or(0),
            modality: col_str(r, "modality").unwrap_or_else(|| vocab::DEFAULT_MODALITY.to_string()),
            client_id: col_int(r, "client_id"), group_id: col_int(r, "group_id"),
            supervisor_id: col_int(r, "supervisor_id"), purpose: col_str(r, "purpose"),
            specify: col_str(r, "specify"), note: col_str(r, "note"), slot_id: col_int(r, "slot_id"),
            site_name: s(r, "site_name"), setting_type: s(r, "setting_type"), degree: s(r, "degree"),
            client_code, group_name, group_type: col_str(r, "group_type"), age_group: col_str(r, "age_group"),
            supervisor_name, supervisor_type: col_str(r, "supervisor_type"), instruments: col_str(r, "instruments"),
            batch_id: col_str(r, "batch_id"), batch_size: col_int(r, "batch_size").unwrap_or(0),
            planned: col_bool(r, "planned"), who,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub id: i64,
    pub client_id: i64,
    pub date: String,
    pub report_type: String,
    pub purpose: String,
    pub note: Option<String>,
    pub client_code: String,
    pub age_group: Option<String>,
    pub degree: String,
    pub instruments: Option<String>,
}

impl Report {
    pub fn from_row(r: &Row) -> Report {
        Report {
            id: col_int(r, "id").unwrap_or(0), client_id: col_int(r, "client_id").unwrap_or(0), date: s(r, "date"),
            report_type: s(r, "report_type"), purpose: col_str(r, "purpose").unwrap_or_else(|| "Clinical".into()),
            note: col_str(r, "note"), client_code: s(r, "client_code"), age_group: col_str(r, "age_group"),
            degree: s(r, "degree"), instruments: col_str(r, "instruments"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub id: i64,
    pub weekday: i64,
    pub time: Option<String>,
    pub site_id: i64,
    pub site_name: String,
    pub category: HourCategory,
    pub activity: String,
    pub minutes: i64,
    pub modality: String,
    pub client_id: Option<i64>,
    pub group_id: Option<i64>,
    pub supervisor_id: Option<i64>,
    pub client_code: Option<String>,
    pub group_name: Option<String>,
    pub supervisor_name: Option<String>,
    pub start_date: String,
    pub end_date: Option<String>,
    pub active: bool,
    pub who: String,
}

impl Slot {
    pub fn from_row(r: &Row) -> Slot {
        let client_code = col_str(r, "client_code");
        let group_name = col_str(r, "group_name");
        let supervisor_name = col_str(r, "supervisor_name");
        let who = client_code.clone().or_else(|| group_name.clone()).or_else(|| supervisor_name.clone()).unwrap_or_default();
        Slot {
            id: col_int(r, "id").unwrap_or(0), weekday: col_int(r, "weekday").unwrap_or(0), time: col_str(r, "time"),
            site_id: col_int(r, "site_id").unwrap_or(0), site_name: s(r, "site_name"),
            category: col_str(r, "category").and_then(|c| HourCategory::from_raw(&c)).unwrap_or(HourCategory::Intervention),
            activity: s(r, "activity"), minutes: col_int(r, "minutes").unwrap_or(0),
            modality: col_str(r, "modality").unwrap_or_else(|| vocab::DEFAULT_MODALITY.to_string()),
            client_id: col_int(r, "client_id"), group_id: col_int(r, "group_id"),
            supervisor_id: col_int(r, "supervisor_id"), client_code, group_name, supervisor_name,
            start_date: s(r, "start_date"), end_date: col_str(r, "end_date"), active: col_bool(r, "active"), who,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SlotOccurrence { pub slot: Slot, pub date: String, pub id: String }

/// A client or a group — the "who" of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum Who { Client(i64), Group(i64) }

impl Who {
    pub fn client_id(self) -> Option<i64> { if let Who::Client(i) = self { Some(i) } else { None } }
    pub fn group_id(self) -> Option<i64> { if let Who::Group(i) = self { Some(i) } else { None } }
}

/// Everything needed to create or update an entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryInput {
    pub date: String,
    pub site_id: Option<i64>,
    pub category: HourCategory,
    pub activity: String,
    pub minutes: i64,
    pub modality: String,
    pub client_id: Option<i64>,
    pub group_id: Option<i64>,
    pub supervisor_id: Option<i64>,
    pub purpose: Option<String>,
    pub specify: Option<String>,
    pub note: Option<String>,
    pub instrument_ids: Vec<i64>,
    pub slot_id: Option<i64>,
    pub batch_id: Option<String>,
    /// When set, an edit puts back this counted/planned state (used by Undo). A future date always means planned.
    pub planned: Option<bool>,
}

impl Default for EntryInput {
    fn default() -> Self {
        EntryInput {
            date: String::new(), site_id: None, category: HourCategory::Intervention, activity: String::new(),
            minutes: 0, modality: vocab::DEFAULT_MODALITY.to_string(), client_id: None, group_id: None,
            supervisor_id: None, purpose: None, specify: None, note: None, instrument_ids: vec![], slot_id: None,
            batch_id: None, planned: None,
        }
    }
}

impl EntryInput {
    pub fn new(date: &str, site_id: Option<i64>, category: HourCategory, activity: &str, minutes: i64) -> Self {
        EntryInput { date: date.into(), site_id, category, activity: activity.into(), minutes, ..Default::default() }
    }

    /// The editable fields of an existing entry.
    pub fn from_entry(e: &Entry, instrument_ids: Vec<i64>) -> Self {
        EntryInput {
            date: e.date.clone(), site_id: Some(e.site_id), category: e.category, activity: e.activity.clone(),
            minutes: e.minutes, modality: e.modality.clone(), client_id: e.client_id, group_id: e.group_id,
            supervisor_id: e.supervisor_id, purpose: e.purpose.clone(), specify: e.specify.clone(),
            note: e.note.clone(), instrument_ids, slot_id: e.slot_id, batch_id: e.batch_id.clone(),
            planned: Some(e.planned),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientInput {
    pub code: String,
    pub site_id: Option<i64>,
    pub age_group: String,
    pub race: Option<String>,
    pub gender: Option<String>,
    pub orientation: Option<String>,
    pub disabilities: Vec<String>,
    pub notes: Option<String>,
    pub opened_on: Option<String>,
    pub kind: ClientKind,
}

impl Default for ClientInput {
    fn default() -> Self {
        ClientInput {
            code: String::new(), site_id: None, age_group: "18-64 years old".into(), race: None, gender: None,
            orientation: None, disabilities: vec![], notes: None, opened_on: None, kind: ClientKind::Therapy,
        }
    }
}

impl ClientInput {
    pub fn new(code: &str, site_id: i64, age_group: &str) -> Self {
        ClientInput { code: code.into(), site_id: Some(site_id), age_group: age_group.into(), ..Default::default() }
    }
}

/// Fields to change on many entries at once. None = leave as is.
/// For `who`, `note` and `specify`, `Some(None)` means "clear it".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryChanges {
    pub activity: Option<String>,
    pub site_id: Option<i64>,
    pub minutes: Option<i64>,
    pub modality: Option<String>,
    pub purpose: Option<String>,
    #[serde(deserialize_with = "double_option")]
    pub who: Option<Option<Who>>,
    #[serde(deserialize_with = "double_option")]
    pub note: Option<Option<String>>,
    #[serde(deserialize_with = "double_option")]
    pub specify: Option<Option<String>>,
    pub shift_days: Option<i64>,
}

/// JSON: a missing key = None (leave as is); `null` = Some(None) (clear).
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where D: serde::Deserializer<'de>, T: Deserialize<'de> {
    Option::<T>::deserialize(d).map(Some)
}

impl EntryChanges {
    pub fn is_empty(&self) -> bool { *self == EntryChanges::default() }

    pub fn apply(&self, input: &mut EntryInput) {
        if let Some(a) = &self.activity { input.activity = a.clone(); }
        if let Some(s) = self.site_id { input.site_id = Some(s); }
        if let Some(m) = self.minutes { input.minutes = m; }
        if let Some(m) = &self.modality { input.modality = m.clone(); }
        if let Some(p) = &self.purpose { input.purpose = Some(p.clone()); }
        if let Some(w) = self.who {
            input.client_id = w.and_then(Who::client_id);
            input.group_id = w.and_then(Who::group_id);
        }
        if let Some(n) = &self.note { input.note = n.clone(); }
        if let Some(s) = &self.specify { input.specify = s.clone(); }
        if let Some(d) = self.shift_days { if d != 0 { input.date = day::add(&input.date, d); } }
    }
}
