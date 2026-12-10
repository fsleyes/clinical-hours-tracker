//! One command, `api(method, args)`, in front of the whole core. The web UI calls it with a
//! method name and a JSON object of arguments; every reply is JSON. Anything that changes data
//! also tells every window to reload (the "changed" event).

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tracker_core::config::{self, AppConfig};
use tracker_core::goals::{self, Metric};
use tracker_core::model::{ClientInput, EntryChanges, EntryInput};
use tracker_core::vocab::{self, HourCategory};
use tracker_core::{aapi, batch, day, export, recap, schema, semester, EntryFilter, Repo};

pub struct AppState {
    pub config: AppConfig,
    pub repo: Option<Repo>,
    pub open_error: Option<String>,
    /// A data folder is configured but has no tracker.db (moved, renamed, or on a drive that isn't connected).
    pub missing_db: bool,
}

impl AppState {
    pub fn new() -> AppState {
        let mut s = AppState { config: AppConfig::load(), repo: None, open_error: None, missing_db: false };
        if s.config.is_configured() { s.open(false); }
        s
    }

    /// Open the configured database. `create` is only true when you've just chosen a folder (or asked
    /// to start fresh); otherwise a missing tracker.db is reported instead of replaced with an empty one.
    pub fn open(&mut self, create: bool) {
        self.repo = None;
        self.missing_db = false;
        let cfg = &self.config;
        if !create && !cfg.db_path().exists() {
            self.missing_db = true;
            self.open_error = Some(format!("Can't find your data: there's no {} in {}.", config::DB_NAME, cfg.data_path().display()));
            return;
        }
        let r = (|| -> tracker_core::Result<Repo> {
            if create { cfg.ensure_dirs()?; } else { std::fs::create_dir_all(cfg.backup_path())?; }
            schema::backup_before_upgrade(&cfg.db_path(), &cfg.backup_path())?;
            let repo = Repo::open(&cfg.db_path().to_string_lossy())?;
            let _ = repo.backup(&cfg.backup_path());
            Ok(repo)
        })();
        match r {
            Ok(repo) => { self.repo = Some(repo); self.open_error = None; }
            Err(e) => {
                self.open_error = Some(format!("Couldn't open your data folder ({}): {e}", cfg.data_path().display()));
            }
        }
    }

    pub fn backup_on_quit(&self) {
        if let Some(r) = &self.repo { let _ = r.backup(&self.config.backup_path()); }
    }
}

type R = Result<Value, String>;

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| format!("Bad argument '{key}': {e}"))
}
fn opt<T: DeserializeOwned>(args: &Value, key: &str) -> Option<T> {
    args.get(key).filter(|v| !v.is_null()).and_then(|v| serde_json::from_value(v.clone()).ok())
}
fn s(args: &Value, key: &str) -> String { opt::<String>(args, key).unwrap_or_default() }
fn os(args: &Value, key: &str) -> Option<String> { opt::<String>(args, key).filter(|x| !x.trim().is_empty()) }
fn j<T: Serialize>(v: T) -> R { serde_json::to_value(v).map_err(|e| e.to_string()) }
fn e<E: std::fmt::Display>(err: E) -> String { err.to_string() }

/// Methods that only read. Everything else broadcasts "changed".
pub fn is_read_only(method: &str) -> bool {
    matches!(method, "status" | "vocab" | "load" | "entries" | "entry" | "lastEntry" | "loggedDates" | "batchEntryIds"
        | "deletionImpact" | "sessionsToSwitch" | "reports" | "reportInstrumentIds" | "instrumentsUsed" | "summary" | "weekly" | "goals"
        | "semesters" | "suggestedNextSemester" | "recap" | "parseClientsText" | "parseClientsFile" | "parseDateList"
        | "repeatingDates" | "meta" | "pickFolder" | "pickFile" | "saveFile" | "reveal" | "openPath" | "defaultExportName"
        | "templateCsv" | "slotOccurrences" | "firstEntryDate" | "parseClientRows" | "csvTable")
}

/// The window theme for an appearance setting: `None` follows the computer.
pub fn native_theme(a: &config::Appearance) -> Option<tauri::Theme> {
    match a.theme {
        config::Theme::System => None,
        config::Theme::Light => Some(tauri::Theme::Light),
        config::Theme::Dark => Some(tauri::Theme::Dark),
    }
}

fn platform() -> &'static str {
    if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" }
}

pub fn call(app: &tauri::AppHandle, st: &mut AppState, method: &str, args: &Value) -> R {
    // methods that work before a data folder is chosen
    match method {
        "status" => {
            let c = &st.config;
            return Ok(json!({
                "ready": st.repo.is_some(), "configured": c.is_configured(), "openError": st.open_error, "missingDb": st.missing_db,
                "dataDir": c.data_path(), "defaultDataDir": config::default_data_dir(), "dbPath": c.db_path(),
                "backupDir": c.backup_path(), "exportDir": c.export_path(), "customExportDir": c.export_dir,
                "envOverride": std::env::var(config::ENV_DATA_DIR).ok(), "configFile": config::config_file(),
                "platform": platform(), "version": env!("CARGO_PKG_VERSION"), "today": day::today(),
                "appearance": c.appearance,
            }));
        }
        "vocab" => {
            let mut v = vocab::as_json();
            v["metrics"] = json!(Metric::ALL.iter().map(|m| json!({"id": m.raw(), "label": m.label(),
                "categories": m.categories().iter().map(|c| c.raw()).collect::<Vec<_>>()})).collect::<Vec<_>>());
            v["semesterPresets"] = json!(semester::PRESETS.iter().map(|p| json!({"id": p.id, "title": p.title,
                "semesters": p.semesters})).collect::<Vec<_>>());
            v["batchFields"] = json!(batch::FIELDS);
            return Ok(v);
        }
        "chooseDataFolder" => {
            // existing: true = "locate my data" — the folder must already hold a tracker.db
            let p = PathBuf::from(s(args, "path"));
            let dir = config::validate(&p, &config::forbidden_dirs()).map_err(e)?;
            if opt::<bool>(args, "existing").unwrap_or(false) && !dir.join(config::DB_NAME).exists() {
                return Err(format!("There's no {} in {}. Pick the folder that holds your Clinical Hours Tracker data.", config::DB_NAME, dir.display()));
            }
            let mut c = st.config.clone();
            c.data_dir = Some(dir.to_string_lossy().into());
            c.save().map_err(e)?;
            st.config = c;
            st.open(true);
            if let Some(err) = &st.open_error { return Err(err.clone()); }
            return Ok(Value::Null);
        }
        "retryOpen" => {
            st.open(false);
            if let Some(err) = &st.open_error { return Err(err.clone()); }
            return Ok(Value::Null);
        }
        "startFreshHere" => {
            if st.config.db_path().exists() { st.open(false); } else { st.open(true); }
            if let Some(err) = &st.open_error { return Err(err.clone()); }
            return Ok(Value::Null);
        }
        "moveDataFolder" => {
            // copy the open database into an empty folder, then switch to it (the old copy stays put)
            let Some(r) = st.repo.as_ref() else { return Err("Choose a data folder first.".into()) };
            let dir = config::validate(Path::new(&s(args, "path")), &config::forbidden_dirs()).map_err(e)?;
            let target = dir.join(config::DB_NAME);
            if target.exists() { return Err(format!("{} already exists. Pick an empty folder.", target.display())); }
            schema::backup_to(&r.conn, &target).map_err(e)?;
            let old = st.config.data_path();
            let mut c = st.config.clone();
            c.data_dir = Some(dir.to_string_lossy().into());
            c.save().map_err(e)?;
            st.config = c;
            st.open(false);
            if let Some(err) = &st.open_error { return Err(err.clone()); }
            return Ok(json!({"new": dir, "old": old}));
        }
        "setAppearance" => {
            let a: config::Appearance = arg(args, "appearance")?;
            let mut c = st.config.clone();
            c.appearance = a.validated().map_err(e)?;
            c.save().map_err(e)?;
            app.set_theme(native_theme(&c.appearance));
            st.config = c;
            return j(&st.config.appearance);
        }
        "setExportFolder" => {
            let mut c = st.config.clone();
            c.export_dir = os(args, "path").map(|p| config::validate(Path::new(&p), &config::forbidden_dirs())
                .map(|d| d.to_string_lossy().into_owned())).transpose().map_err(e)?;
            c.save().map_err(e)?;
            st.config = c;
            return Ok(Value::Null);
        }
        "pickFolder" => return dialogs::pick_folder(app, os(args, "title"), os(args, "start")),
        "pickFile" => return dialogs::pick_file(app, os(args, "title"), opt(args, "extensions").unwrap_or_default()),
        "saveFile" => {
            // the export folder is made on first use; if it can't be (drive gone), the dialog just starts elsewhere
            let start = os(args, "start").filter(|d| std::fs::create_dir_all(d).is_ok());
            return dialogs::save_file(app, os(args, "title"), s(args, "name"), start, opt(args, "extensions").unwrap_or_default());
        }
        "reveal" => return dialogs::reveal(app, &s(args, "path")),
        "openPath" => return dialogs::open_path(app, &s(args, "path")),
        _ => {}
    }

    let today = day::today();
    let cfg = st.config.clone();
    let Some(r) = st.repo.as_ref() else { return Err("Choose a data folder first.".into()) };
    let id = || arg::<i64>(args, "id");

    match method {
        // MARK: snapshot (AppModel.reload)
        "load" => {
            let (count, minutes) = r.totals();
            Ok(json!({
                "today": today,
                "sites": r.sites(false).map_err(e)?, "supervisors": r.supervisors(false).map_err(e)?,
                "instruments": r.instruments(false).map_err(e)?, "clients": r.clients(false).map_err(e)?,
                "groups": r.groups(false).map_err(e)?,
                "members": r.members(None).map_err(e)?,
                "recent": r.entries(&EntryFilter { limit: Some(200), ..Default::default() }).map_err(e)?,
                "slots": r.slots(false).map_err(e)?,
                "pending": r.pending_slot_occurrences("0000-01-01", &today).map_err(e)?,
                "duePlanned": r.due_planned(&today).map_err(e)?,
                "upcomingPlanned": r.upcoming_planned_count(&today),
                "recentWho": r.recent_targets(12).map_err(e)?,
                "semesters": semester::semesters(r, None).map_err(e)?,
                "totalCount": count, "totalMinutes": minutes, "directMinutes": r.direct_minutes(),
                "daysSinceLast": r.days_since_last_entry(&today),
                "internshipStart": r.internship_start(&today),
                "recapSeen": r.meta("recap_seen"),
                "lastCompletedFriday": recap::last_completed_friday(&today),
                "firstRecapFriday": recap::first_recap_friday(r),
            }))
        }
        "meta" => j(r.meta(&s(args, "key"))),
        "firstEntryDate" => j(r.first_entry_date()),
        "setMeta" => { r.set_meta(&s(args, "key"), os(args, "value").as_deref()).map_err(e)?; Ok(Value::Null) }

        // MARK: sites, supervisors, instruments
        "addSite" => j(r.add_site(&s(args, "name"), &s(args, "settingType"), &s(args, "degreeProgram"),
                                  os(args, "startDate").as_deref(), os(args, "endDate").as_deref(), os(args, "notes").as_deref()).map_err(e)?),
        "updateSite" => {
            r.update_site(id()?, &s(args, "name"), &s(args, "settingType"), &s(args, "degreeProgram"),
                          os(args, "startDate").as_deref(), os(args, "endDate").as_deref(), os(args, "notes").as_deref(),
                          opt(args, "active").unwrap_or(true)).map_err(e)?;
            Ok(Value::Null)
        }
        "addSupervisor" => j(r.add_supervisor(&s(args, "name"), &s(args, "supervisorType"), opt(args, "siteId")).map_err(e)?),
        "updateSupervisor" => {
            r.update_supervisor(id()?, &s(args, "name"), &s(args, "supervisorType"), opt(args, "siteId"),
                                opt(args, "active").unwrap_or(true)).map_err(e)?;
            Ok(Value::Null)
        }
        "addInstrument" => j(r.add_instrument(&s(args, "name")).map_err(e)?),
        "updateInstrument" => { r.update_instrument(id()?, &s(args, "name"), opt(args, "active").unwrap_or(true)).map_err(e)?; Ok(Value::Null) }

        // MARK: clients & groups
        "addClient" => {
            let input: ClientInput = arg(args, "input")?;
            let closed: Option<(String, Option<String>)> = opt(args, "closed");
            j(r.tx(|| {
                let cid = r.add_client(&input)?;
                if let Some((on, note)) = &closed { r.close_client(cid, Some(on), note.as_deref())?; }
                Ok(cid)
            }).map_err(e)?)
        }
        "updateClient" => { r.update_client(id()?, &arg(args, "input")?).map_err(e)?; Ok(Value::Null) }
        "closeClient" => { r.close_client(id()?, os(args, "closedOn").as_deref(), os(args, "note").as_deref()).map_err(e)?; Ok(Value::Null) }
        "reopenClient" => { r.reopen_client(id()?).map_err(e)?; Ok(Value::Null) }
        "deleteClient" => { r.delete_client(id()?).map_err(e)?; Ok(Value::Null) }
        "addGroup" => j(r.add_group(&s(args, "name"), &s(args, "groupType"), opt(args, "siteId"), os(args, "ageGroup").as_deref(),
                                    os(args, "notes").as_deref()).map_err(e)?),
        "updateGroup" => {
            r.update_group(id()?, &s(args, "name"), &s(args, "groupType"), opt(args, "siteId"), os(args, "ageGroup").as_deref(),
                           os(args, "notes").as_deref()).map_err(e)?;
            Ok(Value::Null)
        }
        "closeGroup" => { r.close_group(id()?, os(args, "closedOn").as_deref(), os(args, "note").as_deref()).map_err(e)?; Ok(Value::Null) }
        "reopenGroup" => { r.reopen_group(id()?).map_err(e)?; Ok(Value::Null) }
        "deleteGroup" => { r.delete_group(id()?).map_err(e)?; Ok(Value::Null) }
        "sessionsToSwitch" => {
            let (sessions, recurring) = r.sessions_to_switch(id()?, &s(args, "groupType")).map_err(e)?;
            Ok(json!({"sessions": sessions, "recurring": recurring}))
        }
        "addMember" => j(r.add_member(arg(args, "groupId")?, &arg(args, "input")?).map_err(e)?),
        "updateMember" => { r.update_member(id()?, &arg(args, "input")?).map_err(e)?; Ok(Value::Null) }
        "deleteMember" => { r.delete_member(id()?).map_err(e)?; Ok(Value::Null) }
        "deletionImpact" => {
            let (sessions, minutes, reports) = r.deletion_impact(opt(args, "clientId"), opt(args, "groupId")).map_err(e)?;
            Ok(json!({"sessions": sessions, "minutes": minutes, "reports": reports}))
        }

        // MARK: entries
        "entries" => j(r.entries(&arg::<EntryFilter>(args, "filter").unwrap_or_default()).map_err(e)?),
        "entry" => {
            let i = id()?;
            Ok(json!({"entry": r.entry(i).map_err(e)?, "instrumentIds": r.entry_instrument_ids(i).map_err(e)?}))
        }
        "lastEntry" => j(r.last_entry(opt(args, "clientId"), opt(args, "groupId"), opt(args, "supervisorId")).map_err(e)?),
        "loggedDates" => j(r.logged_dates(opt(args, "clientId"), opt(args, "groupId")).map_err(e)?),
        "addEntry" => {
            let i = r.add_entry(&arg::<EntryInput>(args, "input")?).map_err(e)?;
            j(r.entry(i).map_err(e)?)
        }
        "addEntriesBulk" => j(r.add_entries_bulk(&arg::<Vec<EntryInput>>(args, "inputs")?).map_err(e)?),
        "updateEntry" => { r.update_entry(id()?, &arg(args, "input")?).map_err(e)?; Ok(Value::Null) }
        "deleteEntries" => {
            let ids: Vec<i64> = arg(args, "ids")?;
            r.tx(|| { for i in &ids { r.delete_entry(*i)?; } Ok(()) }).map_err(e)?;
            Ok(Value::Null)
        }
        "updateEntries" => {
            let ids: Vec<i64> = arg(args, "ids")?;
            // the "before" values, so the toast's Undo can put them back
            let before: Vec<(i64, EntryInput)> = ids.iter().filter_map(|i| {
                let en = r.entry(*i).ok()??;
                Some((*i, EntryInput::from_entry(&en, r.entry_instrument_ids(*i).unwrap_or_default())))
            }).collect();
            r.update_entries(&ids, &arg::<EntryChanges>(args, "changes")?).map_err(e)?;
            j(before)
        }
        "batchEntryIds" => j(r.batch_entry_ids(&s(args, "batchId")).map_err(e)?),
        "undo" => {
            let del: Vec<i64> = opt(args, "deleteIds").unwrap_or_default();
            let restore: Vec<(i64, EntryInput)> = opt(args, "restore").unwrap_or_default();
            r.tx(|| {
                for i in &del { r.delete_entry(*i)?; }
                for (i, input) in &restore { r.update_entry(*i, input)?; }
                Ok(())
            }).map_err(e)?;
            Ok(Value::Null)
        }
        "duplicateToToday" => {
            let i = id()?;
            let Some(en) = r.entry(i).map_err(e)? else { return Ok(Value::Null) };
            let mut input = EntryInput::from_entry(&en, r.entry_instrument_ids(i).map_err(e)?);
            input.date = today.clone();
            input.note = None;
            input.slot_id = None;
            input.batch_id = None;
            input.planned = None;
            j(r.add_entry(&input).map_err(e)?)
        }

        // MARK: confirming
        "confirmSlot" => j(r.confirm_slot(id()?, &s(args, "date"), opt(args, "minutes")).map_err(e)?),
        "skipSlot" => { r.skip_slot(id()?, &s(args, "date")).map_err(e)?; Ok(Value::Null) }
        "confirmPlanned" => { r.confirm_planned(&arg::<Vec<i64>>(args, "ids")?, &today).map_err(e)?; Ok(Value::Null) }
        "confirmAll" => {
            let pending = r.pending_slot_occurrences("0000-01-01", &today).map_err(e)?;
            let planned: Vec<i64> = r.due_planned(&today).map_err(e)?.iter().map(|x| x.id).collect();
            r.tx(|| {
                for o in &pending { r.confirm_slot(o.slot.id, &o.date, None)?; }
                r.confirm_planned(&planned, &today)
            }).map_err(e)?;
            j(pending.len() + planned.len())
        }

        // MARK: recurring
        "addSlot" => {
            let cat = HourCategory::from_raw(&s(args, "category")).unwrap_or(HourCategory::Intervention);
            j(r.add_slot(arg(args, "weekday")?, opt(args, "siteId"), &s(args, "activity"), arg(args, "minutes")?, cat,
                         &opt::<String>(args, "modality").unwrap_or_else(|| vocab::DEFAULT_MODALITY.into()),
                         opt(args, "clientId"), opt(args, "groupId"), opt(args, "supervisorId"), os(args, "time").as_deref(),
                         os(args, "startDate").as_deref(), None).map_err(e)?)
        }
        "setSlotActive" => { r.set_slot_active(id()?, arg(args, "active")?, os(args, "endDate").as_deref()).map_err(e)?; Ok(Value::Null) }
        "deleteSlot" => { r.delete_slot(id()?).map_err(e)?; Ok(Value::Null) }
        "slotOccurrences" => j(r.pending_slot_occurrences(&s(args, "from"), &s(args, "to")).map_err(e)?),

        // MARK: reports
        "reports" => j(r.reports(opt(args, "clientId")).map_err(e)?),
        "reportInstrumentIds" => j(r.report_instrument_ids(id()?).map_err(e)?),
        "instrumentsUsed" => j(r.instruments_used(arg(args, "clientId")?).map_err(e)?),
        "addReport" => j(r.add_report(opt(args, "clientId"), &s(args, "date"), &s(args, "reportType"), &s(args, "purpose"),
                                      os(args, "note").as_deref(), &opt::<Vec<i64>>(args, "instrumentIds").unwrap_or_default()).map_err(e)?),
        "updateReport" => {
            r.update_report(id()?, &s(args, "date"), &s(args, "reportType"), &s(args, "purpose"), os(args, "note").as_deref(),
                            &opt::<Vec<i64>>(args, "instrumentIds").unwrap_or_default()).map_err(e)?;
            Ok(Value::Null)
        }
        "deleteReports" => {
            let ids: Vec<i64> = arg(args, "ids")?;
            r.tx(|| { for i in &ids { r.delete_report(*i)?; } Ok(()) }).map_err(e)?;
            Ok(Value::Null)
        }

        // MARK: summary, charts, goals
        "summary" => j(aapi::build(r, &opt::<String>(args, "asOf").unwrap_or(today)).map_err(e)?),
        "weekly" => {
            let (from, to) = (s(args, "from"), s(args, "to"));
            let pts = aapi::weekly(r, &from, &to).map_err(e)?;
            let cats: Vec<HourCategory> = opt::<Vec<String>>(args, "categories").unwrap_or_default().iter()
                .filter_map(|c| HourCategory::from_raw(c)).collect();
            let (running, overall) = aapi::running_average(&pts, &cats, &from, &to);
            Ok(json!({"points": pts, "running": running, "overall": overall}))
        }
        "goals" => {
            let as_of = opt::<String>(args, "asOf").unwrap_or(today.clone());
            let set: serde_json::Map<String, Value> = Metric::ALL.iter().map(|m| (m.raw().to_string(), json!(goals::goal(r, *m)))).collect();
            Ok(json!({"deadline": goals::deadline(r, &as_of), "paceWeeks": goals::pace_weeks(r), "goals": set,
                      "projections": goals::all(r, &as_of).map_err(e)?}))
        }
        "setGoal" => {
            let m = Metric::from_raw(&s(args, "metric")).ok_or("Unknown goal")?;
            goals::set_goal(r, m, opt(args, "hours")).map_err(e)?;
            Ok(Value::Null)
        }
        "setDeadline" => { goals::set_deadline(r, &s(args, "date")).map_err(e)?; Ok(Value::Null) }
        "setPaceWeeks" => { goals::set_pace_weeks(r, arg(args, "weeks")?).map_err(e)?; Ok(Value::Null) }

        // MARK: semesters
        "semesters" => j(semester::semesters(r, os(args, "asOf").as_deref()).map_err(e)?),
        "addSemester" => j(semester::add_semester(r, &s(args, "name"), &s(args, "start"), opt(args, "supervisorId")).map_err(e)?),
        "updateSemester" => { semester::update_semester(r, id()?, &s(args, "name"), &s(args, "start"), opt(args, "supervisorId")).map_err(e)?; Ok(Value::Null) }
        "deleteSemester" => { semester::delete_semester(r, id()?).map_err(e)?; Ok(Value::Null) }
        "addPresetSemesters" => {
            let p = semester::PRESETS.iter().find(|p| p.id == s(args, "preset")).ok_or("Unknown preset")?;
            j(semester::add_semesters(r, &p.semesters.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect::<Vec<_>>()).map_err(e)?)
        }
        "suggestedNextSemester" => {
            let (name, start) = semester::suggested_next_semester(r, &today);
            Ok(json!({"name": name, "start": start}))
        }

        // MARK: weekly recap
        "recap" => j(recap::week_recap(r, &s(args, "friday")).map_err(e)?),
        "recapSeen" => {
            let friday = recap::last_completed_friday(&today);
            if r.meta("recap_seen").unwrap_or_default() < friday { r.set_meta("recap_seen", Some(&friday)).map_err(e)?; }
            Ok(Value::Null)
        }

        // MARK: batch
        "parseClientsText" => j(batch::parse_text(&s(args, "text"), Some(r), os(args, "defaultSite").as_deref())),
        "parseClientsFile" => {
            let rows = batch::read_file(Path::new(&s(args, "path"))).map_err(e)?;
            let kind = opt::<tracker_core::model::ClientKind>(args, "defaultKind").unwrap_or_default();
            j(batch::parse_rows(&rows, Some(r), os(args, "defaultSite").as_deref(), None, kind))
        }
        "parseClientRows" => {
            // the review grid: plain strings, no header row
            let rows: Vec<Vec<String>> = arg(args, "rows")?;
            let table: tracker_core::xlsx::Rows = rows.into_iter()
                .map(|r| r.into_iter().map(|c| Some(tracker_core::xlsx::CellValue::Text(c))).collect()).collect();
            let kind = opt::<tracker_core::model::ClientKind>(args, "defaultKind").unwrap_or_default();
            j(batch::parse_rows(&table, Some(r), os(args, "defaultSite").as_deref(), opt(args, "hasHeader"), kind))
        }
        "csvTable" => {
            // pasted text → cells, and whether the first row is a header
            let text = s(args, "text");
            let delim = if text.contains('\t') { '\t' } else { ',' };
            let table = tracker_core::xlsx::csv_parse(&text, delim);
            let header = table.first().map(|f| batch::looks_like_header(f)).unwrap_or(false);
            Ok(json!({"table": table, "header": header}))
        }
        "addClientsBulk" => {
            // rows: [{values, disabilities, errors, close: [on, note] | null}] from the review grid
            let rows: Vec<Value> = arg(args, "rows")?;
            let parsed: Vec<batch::ParsedRow> = rows.iter().map(|v| batch::ParsedRow {
                values: serde_json::from_value(v["values"].clone()).unwrap_or_default(),
                disabilities: serde_json::from_value(v["disabilities"].clone()).unwrap_or_default(),
                errors: serde_json::from_value(v["errors"].clone()).unwrap_or_default(),
                ..Default::default()
            }).collect();
            let closes: Vec<Option<(String, Option<String>)>> = rows.iter()
                .map(|v| serde_json::from_value(v["close"].clone()).ok().flatten()).collect();
            let inputs = batch::to_client_inputs(r, &parsed).map_err(e)?;
            j(r.tx(|| {
                let ids = r.add_clients_bulk(&inputs)?;
                for (cid, c) in ids.iter().zip(&closes) {
                    if let Some((on, note)) = c { r.close_client(*cid, Some(on), note.as_deref().filter(|n| !n.is_empty()))?; }
                }
                Ok(ids)
            }).map_err(e)?)
        }
        "templateCsv" => j(batch::template_csv()),
        "saveText" => { std::fs::write(s(args, "path"), s(args, "text")).map_err(e)?; Ok(Value::Null) }
        "parseDateList" => {
            let (dates, bad) = batch::parse_date_list(&s(args, "text"), opt(args, "year").unwrap_or_else(|| day::year(&today)));
            Ok(json!({"dates": dates, "bad": bad}))
        }
        "repeatingDates" => j(batch::repeating_dates(&s(args, "start"), arg(args, "count")?, opt(args, "everyDays").unwrap_or(7))),

        // MARK: export & backups
        "defaultExportName" => j(export::default_name(&opt::<String>(args, "asOf").unwrap_or(today))),
        "export" => {
            let as_of = opt::<String>(args, "asOf").unwrap_or(today.clone());
            let path = os(args, "path").map(PathBuf::from).unwrap_or_else(|| cfg.export_path().join(export::default_name(&as_of)));
            if let Some(dir) = path.parent() { std::fs::create_dir_all(dir).map_err(|err| format!("Couldn't create the export folder {}: {err}", dir.display()))?; }
            j(export::workbook(r, &path, &as_of).map_err(e)?)
        }
        "backupNow" => j(r.backup(&cfg.backup_path()).map_err(e)?),

        _ => Err(format!("Unknown method: {method}")),
    }
}

mod dialogs {
    use super::*;
    use tauri_plugin_dialog::DialogExt;
    use tauri_plugin_opener::OpenerExt;

    fn path_value(p: Option<tauri_plugin_dialog::FilePath>) -> R {
        Ok(match p.and_then(|f| f.into_path().ok()) { Some(p) => json!(p), None => Value::Null })
    }

    pub fn pick_folder(app: &tauri::AppHandle, title: Option<String>, start: Option<String>) -> R {
        let mut d = app.dialog().file();
        if let Some(t) = title { d = d.set_title(t); }
        if let Some(s) = start { d = d.set_directory(s); }
        path_value(d.blocking_pick_folder())
    }

    pub fn pick_file(app: &tauri::AppHandle, title: Option<String>, ext: Vec<String>) -> R {
        let mut d = app.dialog().file();
        if let Some(t) = title { d = d.set_title(t); }
        if !ext.is_empty() {
            let e: Vec<&str> = ext.iter().map(String::as_str).collect();
            d = d.add_filter("Spreadsheets", &e);
        }
        path_value(d.blocking_pick_file())
    }

    pub fn save_file(app: &tauri::AppHandle, title: Option<String>, name: String, start: Option<String>, ext: Vec<String>) -> R {
        let mut d = app.dialog().file().set_file_name(name);
        if let Some(t) = title { d = d.set_title(t); }
        if let Some(s) = start { d = d.set_directory(s); }
        if !ext.is_empty() {
            let e: Vec<&str> = ext.iter().map(String::as_str).collect();
            d = d.add_filter("File", &e);
        }
        path_value(d.blocking_save_file())
    }

    pub fn reveal(app: &tauri::AppHandle, path: &str) -> R {
        app.opener().reveal_item_in_dir(path).map_err(e)?;
        Ok(Value::Null)
    }

    pub fn open_path(app: &tauri::AppHandle, path: &str) -> R {
        app.opener().open_path(path, None::<&str>).map_err(e)?;
        Ok(Value::Null)
    }
}
