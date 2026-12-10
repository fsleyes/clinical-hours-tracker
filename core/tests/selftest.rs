//! The Mac app's SelfTest suite, check for check, against the Rust core.

mod common;
use common::*;
use std::collections::HashSet;
use tracker_core::aapi::{self, Value};
use tracker_core::batch;
use tracker_core::config;
use tracker_core::day;
use tracker_core::export;
use tracker_core::goals::{self, Metric, PointKind};
use tracker_core::model::{ClientInput, ClientKind, EntryChanges, EntryInput, GroupMemberInput, Who};
use tracker_core::recap;
use tracker_core::schema;
use tracker_core::semester::{self, PRESETS};
use tracker_core::vocab;
use tracker_core::xlsx::{self, CellValue, XStyle, XValue, XWorkbook};
use tracker_core::{EntryFilter, Repo};

fn tmp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{name}-{}", uuid::Uuid::new_v4()))
}
fn temple() -> Vec<(String, String)> {
    PRESETS[0].semesters.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect()
}

#[test]
fn entry_validation() {
    let w = make_world();
    let r = &w.repo;
    assert!(r.add_entry(&e("2026-09-01", w.d_site, I, "Individual Therapy", 60, none())).is_err());
    assert!(r.add_entry(&e("2026-09-01", w.d_site, I, "Group Counseling", 60, g(w.fam))).is_err());
    assert!(r.add_entry(&e("2026-09-01", w.d_site, S, "Individual Supervision", 60, none())).is_err());
    assert!(r.add_entry(&e("2026-09-01", w.d_site, I, "Other Interventions (specify)", 60, c(w.a))).is_err());
    assert!(r.add_entry(&e("2026-09-01", w.d_site, I, "Not a thing", 60, c(w.a))).is_err());
    let id = r.add_entry(&e("2026-09-01", w.d_site, I, "Program Development/Outreach Programming", 90, none())).unwrap();
    assert_eq!(r.entry(id).unwrap().unwrap().degree, "Doctoral");
}

#[test]
fn close_client_ends_slots_and_hides() {
    let w = make_world();
    let r = &w.repo;
    let sid = r.add_slot(0, Some(w.d_site), "Individual Therapy", 60, I, "In person", Some(w.a), None, None, None, Some("2026-09-01"), None).unwrap();
    assert!(!r.pending_slot_occurrences("2026-09-01", "2026-09-30").unwrap().is_empty());
    r.close_client(w.a, Some("2026-09-10"), Some("Terminated — goals met")).unwrap();
    let cl = r.client(w.a).unwrap().unwrap();
    assert!(cl.closed_on.as_deref() == Some("2026-09-10") && cl.closure_note.unwrap_or_default().starts_with("Terminated"));
    assert!(!r.clients(true).unwrap().iter().any(|x| x.id == w.a));
    // the slot ends at closure, but the unconfirmed Monday before it is still there to reconcile
    let occ = r.pending_slot_occurrences("2026-09-01", "2026-09-30").unwrap();
    assert_eq!(occ.iter().map(|o| o.date.as_str()).collect::<Vec<_>>(), ["2026-09-07"]);
    assert!(r.set_slot_active(sid, true, None).is_err(), "a closed case's slot can't be resumed");
    r.reopen_client(w.a).unwrap();
    assert!(r.client(w.a).unwrap().unwrap().closed_on.is_none());
    assert_eq!(r.slots(false).unwrap().first().map(|x| x.id), Some(sid));
}

#[test]
fn slots_confirm_and_skip() {
    let w = make_world();
    let r = &w.repo;
    let sid = r.add_slot(2, Some(w.d_site), "Individual Therapy", 50, I, "In person", Some(w.b), None, None, None, Some("2026-09-01"), None).unwrap();
    let occ = r.pending_slot_occurrences("2026-09-01", "2026-09-21").unwrap();
    assert_eq!(occ.iter().map(|o| o.date.as_str()).collect::<Vec<_>>(), ["2026-09-02", "2026-09-09", "2026-09-16"]);
    r.confirm_slot(sid, &occ[0].date, None).unwrap();
    r.skip_slot(sid, &occ[1].date).unwrap();
    let occ = r.pending_slot_occurrences("2026-09-01", "2026-09-21").unwrap();
    assert_eq!(occ.iter().map(|o| o.date.as_str()).collect::<Vec<_>>(), ["2026-09-16"]);
    let en = r.entries(&EntryFilter::client(w.b)).unwrap().into_iter().next().unwrap();
    assert!(en.minutes == 50 && en.slot_id == Some(sid));
}

#[test]
fn backup_rotation() {
    let w = make_world();
    let dir = tmp("selftest");
    for i in 1..=5 { schema::backup(&w.repo.conn, &dir, 3, &format!("2026-01-0{i}")).unwrap(); }
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
    names.sort();
    assert_eq!(names, ["tracker-2026-01-03.db", "tracker-2026-01-04.db", "tracker-2026-01-05.db"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn data_dir_must_be_outside_app() {
    let app = std::path::PathBuf::from("/tmp/fakeapp");
    assert!(config::validate(&app.join("data"), std::slice::from_ref(&app)).is_err());
    assert!(config::validate(&app, std::slice::from_ref(&app)).is_err());
    assert!(config::validate(std::path::Path::new("/tmp/elsewhere"), &[app]).is_ok());
}

#[test]
fn intervention_rollup() {
    let w = logged();
    let s = aapi::build(&w.repo, "2026-10-01").unwrap();
    let adults = line(&s, "INTERVENTION", "18-64 years old");
    assert!(hours(adults, "Doctoral") == Some(3.0) && count(adults, "Doctoral") == Some(1));
    assert_eq!(hours(line(&s, "INTERVENTION", "13-17 years old"), "Doctoral"), Some(0.75));
    let kids = line(&s, "INTERVENTION", "6-12 years old");
    assert!(hours(kids, "Terminal Masters") == Some(1.0) && hours(kids, "Doctoral") == Some(0.0));
    assert_eq!(count(kids, "Total"), Some(1));
    assert_eq!(hours(line(&s, "INTERVENTION", "Adults (18+)"), "Total"), Some(1.0));
    let grp = line(&s, "INTERVENTION", "18+ years old");
    assert!(hours(grp, "Doctoral") == Some(3.0) && count(grp, "Doctoral") == Some(1));
    assert_eq!(count(line(&s, "INTERVENTION", "Family Therapy (# families)"), "Total"), Some(1));
    assert_eq!(hours(line(&s, "INTERVENTION", "TOTAL INTERVENTION"), "Total"), Some(9.75));
}

#[test]
fn assessment_supervision_support() {
    let w = logged();
    let s = aapi::build(&w.repo, "2026-10-01").unwrap();
    let psy = line(&s, "ASSESSMENT", "Psychodiagnostic");
    assert!(hours(psy, "Doctoral") == Some(4.0) && count(psy, "Doctoral") == Some(2));
    assert_eq!(hours(line(&s, "ASSESSMENT", "Research"), "Total"), Some(1.0));
    let lines = &s.sections.iter().find(|x| x.title == "ASSESSMENT").unwrap().lines;
    let i = lines.iter().position(|l| l.label == "Integrated Psychological Reports (# reports)").unwrap();
    assert!(lines[i + 1].label == "Adults" && count(&lines[i + 1], "Total") == Some(0));
    assert_eq!(count(&lines[i + 2], "Doctoral"), Some(1));
    assert_eq!(hours(line(&s, "SUPERVISION", "Licensed Psychologist"), "Doctoral"), Some(1.0));
    assert_eq!(hours(line(&s, "SUPPORT", "TOTAL SUPPORT"), "Total"), Some(0.5));
    let h = &s.instruments.headers;
    let col = |name: &str| h.iter().position(|x| x == name).unwrap();
    let wisc = s.instruments.rows.iter().find(|r| r[0] == Value::Text("WISC-V".into())).unwrap();
    let scid = s.instruments.rows.iter().find(|r| r[0] == Value::Text("SCID-5".into())).unwrap();
    assert_eq!(wisc[col("Clinical – Children/Adolescents")], Value::Number(2.0));
    assert_eq!(scid[col("Research – Adults")], Value::Number(1.0));
    assert_eq!(scid[col("Integrated reports using it")], Value::Number(1.0));
    assert_eq!(hours(line(&s, "MODALITY", "Telehealth (video)"), "Total"), Some(0.75));
}

#[test]
fn demographics_only_clients_seen() {
    let w = logged();
    let s = aapi::build(&w.repo, "2026-10-01").unwrap();
    let total = line(&s, "CLIENT DEMOGRAPHICS", "Total clients seen");
    assert!(count(total, "Total") == Some(4) && count(total, "Terminal Masters") == Some(1));
    assert_eq!(count(line(&s, "CLIENT DEMOGRAPHICS", "Serious Mental Illness"), "Total"), Some(1));
    let male = line(&s, "CLIENT DEMOGRAPHICS", "Male");
    assert!(count(male, "Doctoral") == Some(1) && count(male, "Terminal Masters") == Some(1));
}

fn member(initials: &str) -> GroupMemberInput { GroupMemberInput { initials: initials.into(), ..Default::default() } }

#[test]
fn group_members_are_not_clients_and_add_no_hours() {
    let w = make_world();
    let r = &w.repo;
    let clients_before = r.clients(false).unwrap().len();
    let totals_before = aapi::build(r, "2026-12-01").unwrap().totals;
    let id = r.add_member(w.grp, &GroupMemberInput {
        age_group: Some("18-64 years old".into()), race: Some("Latino-a/Hispanic".into()), gender: Some("Female".into()),
        disabilities: vec!["Serious Mental Illness".into(), "Serious Mental Illness".into()], notes: Some("  ".into()),
        ..member(" JD ")
    }).unwrap();
    r.add_member(w.grp, &member("AB")).unwrap();
    let ms = r.members(Some(w.grp)).unwrap();
    assert_eq!(ms.iter().map(|m| m.initials.as_str()).collect::<Vec<_>>(), ["AB", "JD"]);
    assert_eq!(ms[1].disabilities, ["Serious Mental Illness"]);
    assert!(ms[1].notes.is_none() && ms[1].gender.as_deref() == Some("Female"));
    assert!(ms[0].age_group.is_none() && ms[0].disabilities.is_empty());
    assert_eq!(r.clients(false).unwrap().len(), clients_before, "members never show up as clients");
    assert_eq!(aapi::build(r, "2026-12-01").unwrap().totals, totals_before);
    assert!(r.add_member(w.grp, &member("jd")).is_err()); // same initials
    assert!(r.add_member(w.grp, &member("  ")).is_err());
    assert!(r.add_member(w.grp, &GroupMemberInput { gender: Some("nope".into()), ..member("XY") }).is_err());
    assert!(r.add_member(9999, &member("XY")).is_err()); // no such group
    r.add_member(w.grp, &member("AA")).unwrap(); // may match a client code

    r.update_member(id, &GroupMemberInput { orientation: Some("Heterosexual".into()), ..member("J.D.") }).unwrap();
    let ms = r.members(Some(w.grp)).unwrap();
    let jd = ms.iter().find(|m| m.id == id).unwrap();
    assert!(jd.initials == "J.D." && jd.gender.is_none() && jd.disabilities.is_empty());
    assert!(r.update_member(id, &member("AB")).is_err());

    r.delete_member(id).unwrap();
    assert_eq!(r.members(None).unwrap().len(), 2);
    let first = r.members(None).unwrap()[0].clone();
    r.update_member(first.id, &GroupMemberInput { disabilities: vec!["Serious Mental Illness".into()], ..member(&first.initials) }).unwrap();
    r.delete_group(w.grp).unwrap();
    assert!(r.members(None).unwrap().is_empty(), "deleting the group removes its members");
    assert_eq!(r.scalar_int("SELECT COUNT(*) FROM group_member_disability", &[]).unwrap(), 0);
}

#[test]
fn upgrading_a_v5_database_adds_group_members_and_keeps_data() {
    let r = raw_db();
    for sql in &schema::MIGRATIONS[..5] { r.exec(sql).unwrap(); }
    r.exec("PRAGMA user_version = 5").unwrap();
    r.exec("INSERT INTO site(name,setting_type,degree_program) VALUES('S','School','Doctoral')").unwrap();
    r.exec("INSERT INTO client_group(name,group_type,site_id) VALUES('G','Group Therapy',1)").unwrap();
    schema::migrate(&r.conn).unwrap();
    assert_eq!(r.groups(false).unwrap().len(), 1);
    assert!(r.members(None).unwrap().is_empty());
    r.add_member(1, &member("AB")).unwrap();
    assert_eq!(r.members(Some(1)).unwrap().len(), 1);
}

#[test]
fn demographics_count_each_member_of_groups_families_and_couples_seen() {
    let w = logged();
    let r = &w.repo;
    let n = |label: &str, column: &str, as_of: &str| {
        line(&aapi::build(r, as_of).unwrap(), "CLIENT DEMOGRAPHICS", label).cells[column].count.unwrap()
    };
    let before = aapi::build(r, "2026-10-01").unwrap();
    r.add_member(w.grp, &GroupMemberInput { gender: Some("Male".into()),
                                            disabilities: vec!["Serious Mental Illness".into()], ..member("G1") }).unwrap();
    r.add_member(w.grp, &member("G2")).unwrap();
    r.add_member(w.fam, &GroupMemberInput { race: Some("Latino-a/Hispanic".into()), gender: Some("Female".into()),
                                            ..member("F1") }).unwrap();
    assert_eq!(n("Total clients seen", "Total", "2026-10-01"), 7, "4 clients + 2 group members + 1 family member");
    assert_eq!(n("Total clients seen", "Doctoral", "2026-10-01"), 6);
    assert_eq!(n("Total clients seen", "Terminal Masters", "2026-10-01"), 1);
    assert_eq!(n("Male", "Total", "2026-10-01"), 3);
    assert_eq!(n("Serious Mental Illness", "Total", "2026-10-01"), 2);
    // hours and the number of groups don't depend on how many members there are
    let after = aapi::build(r, "2026-10-01").unwrap();
    assert_eq!(after.totals, before.totals);
    let cells = |s: &aapi::Summary| s.sections.iter().flat_map(|x| x.lines.iter().map(|l| format!("{:?}", l.cells))).collect::<Vec<_>>();
    assert_eq!(cells(&after), cells(&before));
    // a group with no session yet (or only a later one) doesn't count its members
    let idle = r.add_group("Idle", "Couples Therapy", Some(w.d_site), None, None).unwrap();
    r.add_member(idle, &member("C1")).unwrap();
    assert_eq!(n("Total clients seen", "Total", "2026-10-01"), 7);
    assert_eq!(n("Total clients seen", "Total", "2026-09-01"), 1, "only AA had been seen by then");
}

#[test]
fn changing_a_groups_type_moves_its_logged_planned_and_recurring_sessions() {
    let w = logged();
    let r = &w.repo;
    let slot = r.add_slot(4, Some(w.d_site), "Group Counseling", 90, I, "In person", None, Some(w.grp), None, None,
                          Some("2026-09-18"), None).unwrap();
    r.add_entry(&e("2099-01-02", w.d_site, I, "Group Counseling", 90, g(w.grp))).unwrap(); // planned
    let family_hours = || {
        line(&aapi::build(r, "2026-10-01").unwrap(), "INTERVENTION", "Family Therapy (# families)").cells["Total"].hours.unwrap()
    };
    let save = |t: &str| r.update_group(w.grp, "DBT Group", t, Some(w.d_site), Some("18+ years old"), None).unwrap();
    let activities = || {
        let mut a: Vec<String> = r.entries(&EntryFilter::group(w.grp)).unwrap().into_iter().map(|e| e.activity).collect();
        a.dedup();
        a
    };
    let totals = aapi::build(r, "2026-10-01").unwrap().totals;
    assert_eq!(family_hours(), 1.0);
    assert_eq!(r.sessions_to_switch(w.grp, "Group Therapy").unwrap(), (0, 0));
    assert_eq!(r.sessions_to_switch(w.grp, "Family Therapy").unwrap(), (3, 1));

    save("Family Therapy");
    assert_eq!(activities(), ["Family Therapy"]);
    assert_eq!(r.entries(&EntryFilter::group(w.grp)).unwrap().len(), 3);
    assert_eq!(r.slots(false).unwrap().iter().find(|s| s.id == slot).unwrap().activity, "Family Therapy");
    assert_eq!(family_hours(), 4.0, "1 h already there + two 90-minute sessions");
    assert_eq!(aapi::build(r, "2026-10-01").unwrap().totals, totals);
    r.confirm_slot(slot, "2026-09-18", None).unwrap(); // still confirmable

    save("Couples Therapy");
    assert_eq!(activities(), ["Couples Therapy"]);

    // a type changed before sessions followed it: saving again lines them up
    r.run("UPDATE client_group SET group_type='Group Therapy' WHERE id=?", &[&w.grp]).unwrap();
    save("Group Therapy");
    assert_eq!(activities(), ["Group Counseling"]);

    // a failed save changes nothing
    assert!(r.update_group(w.grp, "Fam 1", "Family Therapy", Some(w.d_site), None, None).is_err());
    assert_eq!(activities(), ["Group Counseling"]);
}

#[test]
fn settings_and_anticipated() {
    let w = logged();
    w.repo.set_meta("internship_start", Some("2027-07-01")).unwrap();
    let s = aapi::build(&w.repo, "2026-10-01").unwrap();
    assert_eq!(hours(line(&s, "TREATMENT SETTINGS", "Department Clinic"), "Total"), Some(12.75));
    assert!(s.anticipated.internship_start == "2027-07-01" && s.anticipated.weeks_left > 30.0);
    let row = &s.anticipated.table.rows[0];
    match (&row[1], &row[4]) { (Value::Number(now), Value::Number(proj)) => assert!(proj > now), _ => panic!() }
}

#[test]
fn export_roundtrip() {
    let w = logged();
    let path = tmp("selftest").with_extension("xlsx");
    export::workbook(&w.repo, &path, "2026-10-01").unwrap();
    let rows = xlsx::read_rows(&path).unwrap();       // the importer reads the "Clients" sheet
    assert_eq!(rows[0][0], Some(CellValue::Text("Client ID / Pseudonym".into())));
    let codes: HashSet<String> = rows[1..].iter().filter_map(|r| match r.first() { Some(Some(CellValue::Text(t))) => Some(t.clone()), _ => None }).collect();
    assert_eq!(codes, ["AA", "BB", "CC", "MM", "ZZ"].map(String::from).into());
    let _ = std::fs::remove_file(path);
}

#[test]
fn batch_parse_old_tracker_headers() {
    let w = make_world();
    let text = "Client ID / Pseudonym\tClinical Setting\tClient Age\tRace / Ethnicity\tGender\tSexual Orientation\tHas Disability?\tDisability Type\tDegree (auto)\n".to_string()
        + "N1\tdept clinic\t18-64 years old\tAfrican American/Black/African Origin\tMale\t\tNo\t\tDoctoral\n"
        + "50031\tDept\t34\twhite\tf\tstraight\tYes\tSMI; learning\t\n"
        + "N3\tDept Clinic\tteen\tmixed\tnonbinary\tqueer\t\t\t\n";
    let rows = batch::parse_text(&text, Some(&w.repo), None);
    assert_eq!(rows.iter().map(|r| r.ok).collect::<Vec<_>>(), [true, true, true], "{:?}", rows.iter().map(|r| &r.errors).collect::<Vec<_>>());
    let r2 = &rows[1].values;
    assert!(r2["site"] == "Dept Clinic" && r2["age_group"] == "18-64 years old");
    assert!(r2["race"] == "European Origin/White" && r2["gender"] == "Female" && r2["orientation"] == "Heterosexual");
    assert_eq!(rows[1].disabilities, ["Serious Mental Illness", "Learning/Cognitive Disability"]);
    assert_eq!(rows[2].values["race"], "Biracial/Multiracial");
    let ids = w.repo.add_clients_bulk(&batch::to_client_inputs(&w.repo, &rows).unwrap()).unwrap();
    assert_eq!(ids.len(), 3);
}

fn text_rows(rows: &[&[&str]]) -> xlsx::Rows {
    rows.iter().map(|r| r.iter().map(|s| Some(CellValue::Text(s.to_string()))).collect()).collect()
}

#[test]
fn batch_errors_and_atomicity() {
    let w = make_world();
    let rows = batch::parse_rows(&text_rows(&[&["X1", "Dept Clinic", "adult"], &["AA", "Dept Clinic", "adult"],
        &["X1", "Dept Clinic", "adult"], &["X4", "Nowhere", "adult"], &["X5", "", "purple"]]),
        Some(&w.repo), None, Some(false), ClientKind::Therapy);
    assert!(rows[0].ok);
    assert!(rows[1].errors.contains_key("code") && rows[2].errors.get("code").is_some_and(|e| e.contains("row 1")));
    assert!(rows[3].errors.contains_key("site"));
    assert!(rows[4].errors.contains_key("site") && rows[4].errors.contains_key("age_group"));
    assert!(batch::to_client_inputs(&w.repo, &rows).is_err());
    let r2 = batch::parse_rows(&text_rows(&[&["Y1", "", "unknown"]]), Some(&w.repo), Some("Old MA Site"), Some(false), ClientKind::Therapy);
    assert!(r2[0].ok && r2[0].values["site"] == "Old MA Site");
    let before = w.repo.clients(false).unwrap().len();
    assert!(w.repo.add_clients_bulk(&[ClientInput::new("Q1", w.d_site, "18-64 years old"), ClientInput::new("Q2", w.d_site, "bogus")]).is_err());
    assert_eq!(w.repo.clients(false).unwrap().len(), before);
}

#[test]
fn batch_read_xlsx_and_template() {
    let w = make_world();
    let mut wb = XWorkbook::new();
    let ws = wb.add("Clients");
    ws.append(vec![XValue::Text("Client ID / Pseudonym".into()), XValue::Text("Clinical Setting".into()), XValue::Text("Client Age".into()), XValue::Text("Case Opened".into())], XStyle::Normal);
    ws.append(vec![XValue::Number(50058.0), XValue::Text("Dept Clinic".into()), XValue::Text("18-64 years old".into()), XValue::Date("2026-09-01".into())], XStyle::Normal);
    let path = tmp("c").with_extension("xlsx");
    wb.save(&path).unwrap();
    let rows = batch::parse_rows(&batch::read_file(&path).unwrap(), Some(&w.repo), None, None, ClientKind::Therapy);
    assert!(rows[0].ok && rows[0].values["code"] == "50058", "{:?}", rows[0].errors);
    assert_eq!(rows[0].values["opened_on"], "2026-09-01");
    let hdr = &xlsx::csv_parse(&batch::template_csv(), ',')[0];
    assert!(batch::looks_like_header(hdr));
    assert_eq!(batch::map_headers(hdr).into_iter().flatten().collect::<Vec<_>>(), batch::FIELDS.map(|f| f.0.to_string()));
    let _ = std::fs::remove_file(path);
}

#[test]
fn batch_add_sessions() {
    let w = make_world();
    let r = &w.repo;
    let (dates, bad) = batch::parse_date_list("9/2/2026\n2026-09-09; 9/16\nNov 6, 2026\nnot a date", 2026);
    assert_eq!(dates, ["2026-09-02", "2026-09-09", "2026-09-16", "2026-11-06"]);
    assert_eq!(bad, ["not a date"]);
    assert_eq!(batch::repeating_dates("2026-09-01", 3, 7), ["2026-09-01", "2026-09-08", "2026-09-15"]);
    let inputs: Vec<EntryInput> = dates.iter().map(|d| e(d, w.d_site, I, "Individual Therapy", 50, c(w.a))).collect();
    assert_eq!(r.add_entries_bulk(&inputs).unwrap().len(), 4);
    assert_eq!(r.entries(&EntryFilter::client(w.a)).unwrap().len(), 4);
    assert!(r.logged_dates(Some(w.a), None).unwrap().contains("2026-09-09"));
    let mut bad = inputs.clone();
    bad.push(e("2026-12-01", w.d_site, I, "Individual Therapy", 0, c(w.a)));
    assert!(r.add_entries_bulk(&bad).is_err());
    assert_eq!(r.entries(&EntryFilter::client(w.a)).unwrap().len(), 4);
}

#[test]
fn delete_client_and_group() {
    let w = logged();
    let r = &w.repo;
    r.add_slot(1, Some(w.d_site), "Individual Therapy", 50, I, "In person", Some(w.b), None, None, None, Some("2026-09-01"), None).unwrap();
    assert_eq!(r.deletion_impact(Some(w.b), None).unwrap(), (3, 225, 1));
    r.delete_client(w.b).unwrap();
    assert!(r.client(w.b).unwrap().is_none());
    assert!(r.entries(&EntryFilter::client(w.b)).unwrap().is_empty() && r.reports(Some(w.b)).unwrap().is_empty());
    assert!(r.slots(false).unwrap().is_empty());
    assert_eq!(r.scalar_int("SELECT COUNT(*) FROM entry_instrument ei LEFT JOIN entry e ON e.id=ei.entry_id WHERE e.id IS NULL", &[]).unwrap(), 0);
    let s = aapi::build(r, "2026-10-01").unwrap();
    assert_eq!(hours(line(&s, "INTERVENTION", "13-17 years old"), "Total"), Some(0.0));
    r.delete_group(w.grp).unwrap();
    assert!(r.group(w.grp).unwrap().is_none() && r.entries(&EntryFilter::group(w.grp)).unwrap().is_empty());
    assert!(r.client(w.a).unwrap().is_some());
}

#[test]
fn batch_ids_and_bulk_edit() {
    let w = make_world();
    let r = &w.repo;
    let dates = batch::repeating_dates("2026-08-06", 13, 7);
    let ids = r.add_entries_bulk(&dates.iter().map(|d| e(d, w.d_site, I, "Group Counseling", 90, g(w.grp))).collect::<Vec<_>>()).unwrap();
    let single = r.add_entry(&e("2026-09-01", w.d_site, I, "Individual Therapy", 50, c(w.a))).unwrap();
    let es = r.entries(&EntryFilter::group(w.grp)).unwrap();
    let bid = es[0].batch_id.clone();
    assert!(bid.is_some() && es.iter().all(|x| x.batch_id == bid && x.batch_size == 13 && x.is_batched()));
    assert!(!r.entry(single).unwrap().unwrap().is_batched());
    let mut got = r.batch_entry_ids(bid.as_deref().unwrap()).unwrap();
    got.sort();
    let mut want = ids.clone();
    want.sort();
    assert_eq!(got, want);
    r.update_entries(&ids, &EntryChanges { minutes: Some(120), ..Default::default() }).unwrap();
    assert!(r.entries(&EntryFilter::group(w.grp)).unwrap().iter().all(|x| x.minutes == 120));
    assert_eq!(r.entry(single).unwrap().unwrap().minutes, 50);
    r.update_entries(&ids[..2], &EntryChanges { modality: Some("Telehealth (video)".into()), note: Some(Some("co-led".into())), shift_days: Some(1), ..Default::default() }).unwrap();
    let first = r.entry(ids[0]).unwrap().unwrap();
    assert!(first.modality == "Telehealth (video)" && first.note.as_deref() == Some("co-led") && first.date == "2026-08-07");
    assert_eq!(first.batch_id, bid);
    assert!(r.update_entries(&ids, &EntryChanges { who: Some(Some(Who::Client(w.a))), ..Default::default() }).is_err());
    assert_eq!(r.entries(&EntryFilter::group(w.grp)).unwrap().len(), 13);
}

fn raw_db() -> Repo {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    Repo::new(conn)
}

#[test]
fn v2_migration_backfills_old_batches() {
    let r = raw_db();
    r.exec(schema::V1).unwrap();
    r.exec("PRAGMA user_version = 1").unwrap();
    r.exec("INSERT INTO site(name,setting_type,degree_program) VALUES('S','School','Doctoral')").unwrap();
    r.exec("INSERT INTO client_group(name,group_type,site_id) VALUES('G','Group Therapy',1)").unwrap();
    r.exec("INSERT INTO client(code,site_id,age_group) VALUES('C',1,'18-64 years old')").unwrap();
    for d in ["2026-08-06", "2026-08-13", "2026-08-20"] {
        r.run("INSERT INTO entry(date,site_id,category,activity,minutes,group_id,created_at) VALUES(?,1,'intervention','Group Counseling',90,1,'2026-11-06 15:00:00')", &[&d]).unwrap();
    }
    r.exec("INSERT INTO entry(date,site_id,category,activity,minutes,client_id,created_at) VALUES('2026-08-06',1,'intervention','Individual Therapy',50,1,'2026-11-06 15:00:00')").unwrap();
    r.exec("INSERT INTO entry(date,site_id,category,activity,minutes,client_id,created_at) VALUES('2026-08-13',1,'intervention','Individual Therapy',50,1,'2026-11-06 15:05:00')").unwrap();
    schema::migrate(&r.conn).unwrap();
    assert_eq!(schema::user_version(&r.conn).unwrap() as usize, schema::MIGRATIONS.len());
    let gs = r.entries(&EntryFilter::group(1)).unwrap();
    assert!(gs.len() == 3 && gs.iter().all(|x| x.is_batched() && x.batch_size == 3));
    assert!(r.entries(&EntryFilter::client(1)).unwrap().iter().all(|x| !x.is_batched()));
    assert_eq!(aapi::build(&r, "2026-12-01").unwrap().totals["intervention"], 6.5);
}

#[test]
fn backup_before_upgrade() {
    let dir = tmp("upg");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tracker.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(schema::V1).unwrap();
        conn.execute_batch("PRAGMA user_version = 1").unwrap();
    }
    let copy = schema::backup_before_upgrade(&path, &dir.join("backups")).unwrap();
    assert!(copy.as_ref().is_some_and(|p| p.exists()));
    let old = rusqlite::Connection::open(copy.unwrap()).unwrap();
    assert_eq!(schema::user_version(&old).unwrap(), 1);
    schema::open(path.to_str().unwrap()).unwrap();
    assert!(schema::backup_before_upgrade(&path, &dir).unwrap().is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn planned_future_sessions() {
    let w = make_world();
    let r = &w.repo;
    let today = day::today();
    let (past, future) = (day::add(&today, -3), day::add(&today, 10));
    r.add_entry(&e(&past, w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    let fut = r.add_entry(&e(&future, w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    assert!(r.entry(fut).unwrap().unwrap().planned);
    assert_eq!(r.totals().1, 60);
    let far = day::add(&today, 60);
    assert_eq!(aapi::build(r, &far).unwrap().totals["intervention"], 1.0);
    let cl = r.client(w.a).unwrap().unwrap();
    assert!(cl.n_sessions == 1 && cl.minutes == 60 && cl.n_planned == 1 && cl.last_seen.as_deref() == Some(past.as_str()));
    assert!(r.due_planned(&today).unwrap().is_empty() && r.upcoming_planned_count(&today) == 1);
    r.confirm_planned(&[fut], &day::add(&future, -1)).unwrap();
    assert!(r.entry(fut).unwrap().unwrap().planned);
    assert_eq!(r.due_planned(&future).unwrap().iter().map(|x| x.id).collect::<Vec<_>>(), [fut]);
    r.confirm_planned(&[fut], &future).unwrap();
    assert!(!r.entry(fut).unwrap().unwrap().planned && r.totals().1 == 120);
    let mut input = EntryInput::from_entry(&r.entry(fut).unwrap().unwrap(), vec![]);
    input.date = day::add(&today, 5);
    r.update_entry(fut, &input).unwrap();
    assert!(r.entry(fut).unwrap().unwrap().planned && r.totals().1 == 60);
    let ids = r.add_entries_bulk(&[past.clone(), today.clone(), future.clone()].iter().map(|d| e(d, w.d_site, I, "Individual Therapy", 50, c(w.b))).collect::<Vec<_>>()).unwrap();
    assert_eq!(ids.iter().map(|i| r.entry(*i).unwrap().unwrap().planned).collect::<Vec<_>>(), [false, false, true]);
    let path = tmp("p").with_extension("xlsx");
    export::workbook(r, &path, &far).unwrap();
    let _ = std::fs::remove_file(path);
}

#[test]
fn v3_migration_marks_sessions_entered_ahead() {
    let r = raw_db();
    r.exec(schema::V1).unwrap(); r.exec(schema::V2).unwrap(); r.exec("PRAGMA user_version = 2").unwrap();
    r.exec("INSERT INTO site(name,setting_type,degree_program) VALUES('S','School','Doctoral')").unwrap();
    r.exec("INSERT INTO client(code,site_id,age_group) VALUES('C',1,'18-64 years old')").unwrap();
    r.exec("INSERT INTO entry(date,site_id,category,activity,minutes,client_id,created_at) VALUES('2026-09-01',1,'intervention','Individual Therapy',50,1,'2026-09-02 15:00:00')").unwrap();
    r.exec("INSERT INTO entry(date,site_id,category,activity,minutes,client_id,created_at) VALUES('2026-12-01',1,'intervention','Individual Therapy',50,1,'2026-11-06 15:00:00')").unwrap();
    schema::migrate(&r.conn).unwrap();
    let es = r.entries(&EntryFilter::client(1)).unwrap();
    assert!(es.iter().find(|x| x.date == "2026-12-01").unwrap().planned);
    assert!(!es.iter().find(|x| x.date == "2026-09-01").unwrap().planned);
}

#[test]
fn report_editing() {
    let w = logged();
    let r = &w.repo;
    let rep = r.reports(Some(w.b)).unwrap().remove(0);
    r.update_report(rep.id, "2026-09-25", "Standard Report", "Research", Some("revised"), &[w.wisc]).unwrap();
    let x = r.reports(Some(w.b)).unwrap().remove(0);
    assert!(x.date == "2026-09-25" && x.report_type == "Standard Report" && x.purpose == "Research" && x.note.as_deref() == Some("revised"));
    assert_eq!(r.report_instrument_ids(rep.id).unwrap(), [w.wisc]);
    assert!(r.update_report(rep.id, "", "Standard Report", "Clinical", None, &[]).is_err());
    let s = aapi::build(r, "2026-10-01").unwrap();
    let lines = &s.sections.iter().find(|x| x.title == "ASSESSMENT").unwrap().lines;
    let i = lines.iter().position(|l| l.label == "Integrated Psychological Reports (# reports)").unwrap();
    assert_eq!(count(&lines[i + 2], "Total"), Some(0));
}

#[test]
fn weekly_range_and_running_average() {
    let w = make_world();
    let r = &w.repo;
    r.add_entry(&e("2026-09-08", w.d_site, I, "Individual Therapy", 120, c(w.a))).unwrap();
    r.add_entry(&e("2026-09-22", w.d_site, I, "Individual Therapy", 240, c(w.a))).unwrap();
    r.add_entry(&e("2026-09-22", w.d_site, P, "Chart Review", 600, none())).unwrap();
    let pts = aapi::weekly(r, "2026-09-07", "2026-09-27").unwrap();
    let weeks: HashSet<&str> = pts.iter().map(|p| p.week_start.as_str()).collect();
    assert_eq!(weeks, ["2026-09-07", "2026-09-14", "2026-09-21"].into());
    let (run, overall) = aapi::running_average(&pts, &[I], "2026-09-07", "2026-09-27");
    assert_eq!(run.iter().map(|p| p.average).collect::<Vec<_>>(), [2.0, 1.0, 2.0]);
    assert_eq!(overall, 2.0);
    let (_, both) = aapi::running_average(&pts, &[I, A], "2026-09-07", "2026-09-27");
    assert_eq!(both, 2.0);
    assert_eq!(r.first_entry_date().as_deref(), Some("2026-09-08"));
}

#[test]
fn goal_projections() {
    let w = make_world();
    let r = &w.repo;
    for d in batch::repeating_dates("2026-08-05", 9, 7) { r.add_entry(&e(&d, w.d_site, I, "Individual Therapy", 120, c(w.a))).unwrap(); }
    r.add_entry(&e("2026-09-30", w.d_site, S, "Individual Supervision", 60, s(w.sup))).unwrap();
    let p = goals::projection(r, Metric::Intervention, 30.0, "2026-11-01", "2026-09-30", 8).unwrap();
    assert!(p.current == 18.0 && p.remaining == 12.0);
    assert_eq!(p.pace_per_week, 2.0);
    assert_eq!(p.weeks_left, 4.6);
    assert_eq!(p.needed_per_week, Some(2.63));
    assert!(p.projected == 27.14 && !p.on_track && (p.shortfall - 2.86).abs() < 0.01);
    assert_eq!(p.projected_hit_date.as_deref(), Some("2026-11-11"));
    assert!(p.points.iter().any(|x| x.kind == PointKind::Needed && x.date == "2026-11-01" && x.hours == 30.0));
    assert_eq!(p.points.iter().filter(|x| x.kind == PointKind::Actual).last().map(|x| x.hours), Some(18.0));
    let easy = goals::projection(r, Metric::Intervention, 25.0, "2026-11-01", "2026-09-30", 8).unwrap();
    assert!(easy.on_track && !easy.is_met);
    let met = goals::projection(r, Metric::Intervention, 10.0, "2026-11-01", "2026-09-30", 8).unwrap();
    assert!(met.is_met && met.remaining == 0.0 && met.needed_per_week.is_none() && met.progress == 1.0);
    assert_eq!(goals::projection(r, Metric::Total, 100.0, "2026-11-01", "2026-09-30", 8).unwrap().current, 19.0);
    assert_eq!(goals::projection(r, Metric::Direct, 100.0, "2026-11-01", "2026-09-30", 8).unwrap().current, 18.0);
    let late = goals::projection(r, Metric::Intervention, 30.0, "2026-09-01", "2026-09-30", 8).unwrap();
    assert!(late.weeks_left == 0.0 && late.needed_per_week.is_none() && late.projected == 18.0);
    assert_eq!(goals::deadline(r, "2026-10-01"), "2026-11-01");
    assert_eq!(goals::deadline(r, "2026-11-02"), "2027-11-01");
    goals::set_deadline(r, "2026-11-15").unwrap();
    goals::set_goal(r, Metric::Intervention, Some(300.0)).unwrap();
    goals::set_goal(r, Metric::Direct, Some(400.0)).unwrap();
    goals::set_goal(r, Metric::Direct, None).unwrap();
    assert!(goals::deadline(r, &day::today()) == "2026-11-15" && goals::goal(r, Metric::Intervention) == Some(300.0) && goals::goal(r, Metric::Direct).is_none());
    assert_eq!(goals::all(r, "2026-09-30").unwrap().iter().map(|p| p.metric).collect::<Vec<_>>(), [Metric::Intervention]);
    assert!(goals::set_goal(r, Metric::Total, Some(-5.0)).is_err());
    let today = day::today();
    r.add_entry(&e(&day::add(&today, 10), w.d_site, I, "Individual Therapy", 90, c(w.a))).unwrap();
    let pl = goals::projection(r, Metric::Intervention, 30.0, &day::add(&today, 30), &today, 8).unwrap();
    assert!(pl.planned_before_deadline == 1.5 && pl.current == 18.0);
}

#[test]
fn client_type_therapy_vs_assessment() {
    let w = make_world();
    let r = &w.repo;
    let new_t = r.add_client(&ClientInput::new("NT", w.d_site, "18-64 years old")).unwrap();
    let new_a = r.add_client(&ClientInput { kind: ClientKind::Assessment, ..ClientInput::new("NA", w.d_site, "6-12 years old") }).unwrap();
    let kind = |id| r.client(id).unwrap().unwrap().kind;
    assert!(kind(new_t) == ClientKind::Therapy && kind(new_a) == ClientKind::Assessment);
    r.add_entry(&e("2026-09-01", w.d_site, A, "Psychodiagnostic", 120, Opt { purpose: Some("Clinical"), ..c(new_t) })).unwrap();
    assert!(kind(new_t) == ClientKind::Assessment && r.client(new_t).unwrap().unwrap().designated_kind == ClientKind::Therapy);
    r.add_entry(&e("2026-09-08", w.d_site, I, "Individual Therapy", 50, c(new_a))).unwrap();
    assert_eq!(kind(new_a), ClientKind::Therapy);
    let fut = r.add_client(&ClientInput { kind: ClientKind::Assessment, ..ClientInput::new("FU", w.d_site, "18-64 years old") }).unwrap();
    r.add_entry(&e(&day::add(&day::today(), 7), w.d_site, I, "Individual Therapy", 50, c(fut))).unwrap();
    assert_eq!(kind(fut), ClientKind::Therapy);
    r.update_client(new_t, &ClientInput { kind: ClientKind::Assessment, ..ClientInput::new("NT", w.d_site, "18-64 years old") }).unwrap();
    assert_eq!(r.client(new_t).unwrap().unwrap().designated_kind, ClientKind::Assessment);
    let rows = batch::parse_rows(&text_rows(&[&["Client ID", "Clinical Setting", "Client Age", "Type"],
        &["B1", "Dept Clinic", "adult", "assessment"], &["B2", "Dept Clinic", "adult", "Therapy"],
        &["B3", "Dept Clinic", "adult", ""], &["B4", "Dept Clinic", "adult", "purple"]]), Some(r), None, None, ClientKind::Assessment);
    assert_eq!(rows.iter().map(|x| x.values["kind"].as_str()).collect::<Vec<_>>(), ["assessment", "therapy", "assessment", "assessment"]);
    assert!(rows[3].errors["code"].contains("client type"));
    let ids = r.add_clients_bulk(&batch::to_client_inputs(r, &rows[..3]).unwrap()).unwrap();
    assert_eq!(ids.iter().map(|i| kind(*i)).collect::<Vec<_>>(), [ClientKind::Assessment, ClientKind::Therapy, ClientKind::Assessment]);
    assert!(batch::parse_kind("Testing") == Some(ClientKind::Assessment) && batch::parse_kind("tx") == Some(ClientKind::Therapy) && batch::parse_kind("x").is_none());
}

#[test]
fn v4_migration_sets_type_from_sessions() {
    let r = raw_db();
    for v in [schema::V1, schema::V2, schema::V3] { r.exec(v).unwrap(); }
    r.exec("PRAGMA user_version = 3").unwrap();
    r.exec("INSERT INTO site(name,setting_type,degree_program) VALUES('S','School','Doctoral')").unwrap();
    for code in ["T", "A", "N"] { r.run("INSERT INTO client(code,site_id,age_group) VALUES(?,1,'18-64 years old')", &[&code]).unwrap(); }
    r.exec("INSERT INTO entry(date,site_id,category,activity,minutes,client_id) VALUES('2026-09-01',1,'intervention','Individual Therapy',50,1)").unwrap();
    r.exec("INSERT INTO entry(date,site_id,category,activity,minutes,client_id,purpose) VALUES('2026-09-01',1,'assessment','Psychodiagnostic',120,2,'Clinical')").unwrap();
    schema::migrate(&r.conn).unwrap();
    let cs = r.clients(false).unwrap();
    assert_eq!(cs.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(), ["A", "N", "T"]);
    assert_eq!(cs.iter().map(|x| x.kind).collect::<Vec<_>>(), [ClientKind::Assessment, ClientKind::Therapy, ClientKind::Therapy]);
    assert_eq!(cs[0].designated_kind, ClientKind::Assessment);
}

#[test]
fn supervisor_stats_and_sessions() {
    let w = make_world();
    let r = &w.repo;
    let other = r.add_supervisor("Dr. Two", vocab::SUPERVISOR_TYPES[1], Some(w.d_site)).unwrap();
    r.add_entry(&e("2026-09-01", w.d_site, S, "Individual Supervision", 60, s(w.sup))).unwrap();
    r.add_entry(&e("2026-09-08", w.d_site, S, "Group Supervision", 90, s(w.sup))).unwrap();
    r.add_entry(&e("2026-09-09", w.d_site, S, "Individual Supervision", 30, s(other))).unwrap();
    r.add_entry(&e(&day::add(&day::today(), 7), w.d_site, S, "Individual Supervision", 60, s(w.sup))).unwrap();
    let s1 = r.supervisors(false).unwrap().into_iter().find(|x| x.id == w.sup).unwrap();
    assert!(s1.n_sessions == 2 && s1.minutes == 150 && s1.individual_minutes == 60 && s1.group_minutes == 90);
    assert!(s1.last_seen.as_deref() == Some("2026-09-08") && s1.n_planned == 1);
    assert_eq!(r.entries(&EntryFilter::supervisor(w.sup)).unwrap().len(), 3);
    assert_eq!(r.entries(&EntryFilter::supervisor(other)).unwrap().iter().map(|x| x.minutes).collect::<Vec<_>>(), [30]);
}

#[test]
fn batch_clients_closed_column() {
    let w = make_world();
    let rows = batch::parse_rows(&text_rows(&[&["Client ID", "Clinical Setting", "Client Age", "Closed"],
        &["K1", "Dept Clinic", "adult", "2026-05-30"], &["K2", "Dept Clinic", "adult", "yes"],
        &["K3", "Dept Clinic", "adult", "no"], &["K4", "Dept Clinic", "adult", ""], &["K5", "Dept Clinic", "adult", "maybe"]]),
        Some(&w.repo), None, None, ClientKind::Therapy);
    assert!(rows[0].values.get("closed").map(String::as_str) == Some("1") && rows[0].values.get("closed_on").map(String::as_str) == Some("2026-05-30"));
    assert!(rows[1].values.get("closed").map(String::as_str) == Some("1") && !rows[1].values.contains_key("closed_on"));
    assert!(!rows[2].values.contains_key("closed") && !rows[3].values.contains_key("closed"));
    assert!(rows[4].errors["code"].contains("closed"));
}

#[test]
fn csv_parser() {
    let rows = xlsx::csv_parse("a,\"b,c\",\"he said \"\"hi\"\"\"\n1,2,3\n", ',');
    assert_eq!(rows, vec![vec!["a", "b,c", "he said \"hi\""], vec!["1", "2", "3"]]);
}

#[test]
fn weekly_recap() {
    assert_eq!(recap::last_completed_friday("2026-11-07"), "2026-11-06");
    assert_eq!(recap::last_completed_friday("2026-11-09"), "2026-11-06");
    assert_eq!(recap::last_completed_friday("2026-11-13"), "2026-11-06");
    assert_eq!(recap::milestones(2900, 3100, 50), [50]);
    assert_eq!(recap::milestones(0, 6000, 50), [50, 100]);
    assert!(recap::milestones(3000, 3060, 50).is_empty());
    let w = make_world();
    let r = &w.repo;
    r.add_entry(&e("2026-10-20", w.d_site, I, "Individual Therapy", 600, c(w.a))).unwrap();
    r.add_entry(&e("2026-10-31", w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    r.add_entry(&e("2026-11-03", w.d_site, A, "Psychodiagnostic", 120, Opt { inst: vec![w.scid], purpose: Some("Clinical"), ..c(w.b) })).unwrap();
    r.add_entry(&e("2026-11-03", w.d_site, S, "Individual Supervision", 60, s(w.sup))).unwrap();
    r.add_entry(&e("2026-11-06", w.d_site, I, "Group Counseling", 90, g(w.grp))).unwrap();
    r.add_entry(&e("2026-11-07", w.d_site, P, "Clinical Writing/Progress Notes", 30, none())).unwrap();
    let x = recap::week_recap(r, "2026-11-06").unwrap();
    assert!(x.start == "2026-10-31" && x.days.len() == 7 && x.days.last().map(String::as_str) == Some("2026-11-06"));
    assert!(x.minutes == 330 && x.sessions == 4);
    assert!(x.by_category["intervention"] == 150 && x.by_category["assessment"] == 120 && x.by_category["supervision"] == 60);
    assert!(x.by_day["2026-11-03"] == 180 && x.by_day["2026-11-01"] == 0);
    assert!(x.people == 3 && x.new_people == ["BB", "DBT Group"], "{:?}", x.new_people);
    assert!(x.instruments.iter().map(|i| i.name.as_str()).collect::<Vec<_>>() == ["SCID-5"] && x.instruments[0].count == 1);
    assert!(x.total_before == 600 && x.total_after == 930 && x.direct_before == 600 && x.direct_after == 870);
    assert_eq!(x.average_minutes, Some(300));
    assert_eq!(recap::first_recap_friday(r).as_deref(), Some("2026-10-23"));
    assert!(recap::week_recap(r, "2026-10-16").unwrap().is_empty());
}

#[test]
fn semesters() {
    let w = make_world();
    let r = &w.repo;
    assert!(semester::semesters(r, None).unwrap().is_empty());
    let pair = |n: &str, s: &str| (n.to_string(), s.to_string());
    assert_eq!(semester::suggested_next_semester(r, "2026-11-12"), pair("Fall 2026", "2026-08-24"));
    assert_eq!(semester::suggested_next_semester(r, "2026-03-01"), pair("Spring 2026", "2026-01-12"));
    assert_eq!(semester::suggested_next_semester(r, "2026-06-01"), pair("Summer 2026", "2026-05-13"));
    assert_eq!(semester::add_semesters(r, &temple()).unwrap(), 9);
    assert_eq!(semester::add_semesters(r, &temple()).unwrap(), 0);
    let sems = semester::semesters(r, None).unwrap();
    assert!(sems.len() == 9 && sems[0].name == "Fall 2024" && sems[0].end.as_deref() == Some("2025-01-12"));
    assert!(sems[8].name == "Summer 2027" && sems[8].end.is_none());
    let summer = r.add_supervisor("Dr. Summer", vocab::SUPERVISOR_TYPES[0], Some(w.d_site)).unwrap();
    let fall = r.add_supervisor("Dr. Fall", vocab::SUPERVISOR_TYPES[0], Some(w.d_site)).unwrap();
    for d in ["2025-06-05", "2025-07-10", "2025-07-31", "2025-08-07", "2025-08-14"] {
        r.add_entry(&e(d, w.d_site, S, "Group Supervision", 60, s(summer))).unwrap();
    }
    for d in ["2025-08-07", "2025-08-14", "2025-09-04", "2025-10-02", "2025-11-06", "2025-12-10"] {
        r.add_entry(&e(d, w.d_site, S, "Group Supervision", 60, s(fall))).unwrap();
    }
    r.add_entry(&e("2025-08-14", w.d_site, I, "Individual Therapy", 50, c(w.a))).unwrap();
    r.add_entry(&e("2025-12-22", w.d_site, I, "Individual Therapy", 50, c(w.a))).unwrap();
    let sems = semester::semesters(r, None).unwrap();
    let s25 = sems.iter().find(|x| x.name == "Summer 2025").unwrap();
    let f25 = sems.iter().find(|x| x.name == "Fall 2025").unwrap();
    assert!(s25.auto_supervisor_id == Some(summer) && f25.auto_supervisor_id == Some(fall));
    assert!(f25.supervisor_name.as_deref() == Some("Dr. Fall") && f25.start == "2025-08-25" && f25.end.as_deref() == Some("2026-01-11"));
    assert_eq!((s25.by_category["supervision"], f25.by_category["supervision"]), (300, 360));
    assert_eq!((s25.by_category["intervention"], f25.by_category["intervention"]), (50, 50));
    semester::update_semester(r, f25.id, "Fall 2025", &f25.start, Some(summer)).unwrap();
    assert_eq!(semester::semesters(r, None).unwrap().iter().find(|x| x.id == f25.id).unwrap().supervisor_name.as_deref(), Some("Dr. Summer"));
    assert!(semester::add_semester(r, "Dup", "2025-08-25", None).is_err());
    assert!(semester::add_semester(r, " ", "2027-08-23", None).is_err());
    let next = semester::suggested_next_semester(r, &day::today());
    assert_eq!(next, pair("Fall 2027", "2027-08-23"));
    semester::add_semester(r, &next.0, "2027-08-23", None).unwrap();
    assert_eq!(semester::semesters(r, None).unwrap().iter().find(|x| x.name == "Summer 2027").unwrap().end.as_deref(), Some("2027-08-22"));
}

#[test]
fn review_fixes() {
    assert!(aapi::credited(50) == 60 && aapi::credited(60) == 60 && aapi::credited(61) == 75 && aapi::credited(1) == 15);
    assert_eq!(aapi::cutoff("2026-11-10"), "2026-09-30");
    let w = make_world();
    let r = &w.repo;
    r.add_entry(&e("2026-09-01", w.d_site, I, "Individual Therapy", 50, c(w.a))).unwrap();
    r.add_entry(&e("2026-09-08", w.d_site, I, "Individual Therapy", 50, c(w.a))).unwrap();
    assert_eq!(aapi::build(r, "2026-12-01").unwrap().totals["intervention"], 2.0);

    let w = make_world();
    let r = &w.repo;
    let slot = r.add_slot(1, Some(w.d_site), "Individual Therapy", 60, I, "In person", Some(w.a), None, None, None, Some("2026-09-01"), None).unwrap();
    r.add_entry(&e("2026-09-01", w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    let occ = r.pending_slot_occurrences("2026-09-01", "2026-09-14").unwrap();
    assert_eq!(occ.iter().map(|o| o.date.as_str()).collect::<Vec<_>>(), ["2026-09-08"]);
    r.add_entry(&e("2026-09-08", w.d_site, A, "Psychodiagnostic", 60, Opt { purpose: Some("Clinical"), ..c(w.a) })).unwrap();
    let occ = r.pending_slot_occurrences("2026-09-01", "2026-09-14").unwrap();
    assert!(occ.len() == 1 && occ[0].date == "2026-09-08" && occ[0].slot.id == slot);
    assert_eq!(r.pending_slot_occurrences("0000-01-01", "2026-12-31").unwrap().len(), 17);

    let w = make_world();
    let r = &w.repo;
    let id = r.add_entry(&e("2026-09-01", w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    let before = EntryInput::from_entry(&r.entry(id).unwrap().unwrap(), vec![]);
    r.update_entries(&[id], &EntryChanges { shift_days: Some(3650), ..Default::default() }).unwrap();
    assert!(r.entry(id).unwrap().unwrap().planned);
    r.update_entry(id, &before).unwrap();
    assert!(!r.entry(id).unwrap().unwrap().planned && r.totals().1 == 60);
    let mut p = before.clone();
    p.date = day::add(&day::today(), 3);
    r.update_entry(id, &p).unwrap();
    let mut back = EntryInput::from_entry(&r.entry(id).unwrap().unwrap(), vec![]);
    back.date = "2026-09-02".into();
    r.update_entry(id, &back).unwrap();
    assert!(r.entry(id).unwrap().unwrap().planned);

    let w = make_world();
    let r = &w.repo;
    let u = r.add_client(&client("UU", w.d_site, "Unknown age", None, Some("Female"))).unwrap();
    r.add_report(Some(u), "2026-09-01", vocab::INTEGRATED_REPORT, "Clinical", None, &[]).unwrap();
    let s = aapi::build(r, "2026-12-01").unwrap();
    assert!(s.sections.iter().flat_map(|x| &x.lines).any(|l| l.label.starts_with("Age not set") && l.cells.values().any(|c| c.count == Some(1))));

    let w = make_world();
    let r = &w.repo;
    r.add_entry(&e("2026-09-01", w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    r.add_entry(&e("2026-10-06", w.d_site, I, "Individual Therapy", 60, c(w.a))).unwrap();
    r.add_entry(&e("2026-10-06", w.d_site, I, "Individual Therapy", 60, c(w.b))).unwrap();
    let cut: Vec<_> = r.entries(&EntryFilter::until("2026-09-30")).unwrap().into_iter().filter(|x| !x.planned).collect();
    let cs = export::clients_as_of(r, &cut, "2026-09-30").unwrap();
    let a = cs.iter().find(|x| x.id == w.a).unwrap();
    assert!(a.n_sessions == 1 && a.last_seen.as_deref() == Some("2026-09-01"));
    assert!(!cs.iter().any(|x| x.id == w.b));
    semester::add_semesters(r, &temple()).unwrap();
    assert_eq!(semester::semesters(r, Some("2026-09-30")).unwrap().iter().map(|x| x.sessions).sum::<i64>(), 1);
}

#[test]
fn recurring_supervision_slots_with_one_supervisor_stay_separate() {
    // individual (30 min) and group (60 min) supervision with the same supervisor, same Wednesday
    let w = make_world();
    let r = &w.repo;
    let ind = r.add_slot(2, Some(w.d_site), "Individual Supervision", 30, vocab::HourCategory::Supervision, "In person", None, None, Some(w.sup), None, Some("2026-09-01"), None).unwrap();
    let grp = r.add_slot(2, Some(w.d_site), "Group Supervision", 60, vocab::HourCategory::Supervision, "In person", None, None, Some(w.sup), None, Some("2026-09-01"), None).unwrap();
    assert_eq!(r.pending_slot_occurrences("2026-09-01", "2026-09-07").unwrap().len(), 2);
    r.confirm_slot(ind, "2026-09-02", None).unwrap();
    let occ = r.pending_slot_occurrences("2026-09-01", "2026-09-07").unwrap();
    assert!(occ.len() == 1 && occ[0].slot.id == grp, "confirming one slot must not hide the other");
    r.confirm_slot(grp, "2026-09-02", None).unwrap();
    assert!(r.pending_slot_occurrences("2026-09-01", "2026-09-07").unwrap().is_empty());
    assert_eq!(aapi::build(r, "2026-12-01").unwrap().totals["supervision"], 1.5);

    // a hand-logged group supervision covers only the group slot
    r.add_entry(&e("2026-09-09", w.d_site, vocab::HourCategory::Supervision, "Group Supervision", 60, s(w.sup))).unwrap();
    let occ = r.pending_slot_occurrences("2026-09-08", "2026-09-14").unwrap();
    assert!(occ.len() == 1 && occ[0].slot.id == ind);
}

#[test]
fn one_hand_logged_session_covers_one_occurrence() {
    // two weekly slots for the same client on the same day; one session logged by hand covers just one
    let w = make_world();
    let r = &w.repo;
    r.add_slot(2, Some(w.d_site), "Individual Therapy", 50, I, "In person", Some(w.a), None, None, None, Some("2026-09-01"), None).unwrap();
    r.add_slot(2, Some(w.d_site), "Individual Therapy", 50, I, "Telehealth (video)", Some(w.a), None, None, None, Some("2026-09-01"), None).unwrap();
    r.add_entry(&e("2026-09-02", w.d_site, I, "Individual Therapy", 50, c(w.a))).unwrap();
    assert_eq!(r.pending_slot_occurrences("2026-09-01", "2026-09-07").unwrap().len(), 1);
}

#[test]
fn pause_keeps_past_occurrences_and_resume_skips_the_paused_weeks() {
    let w = make_world();
    let r = &w.repo;
    let sid = r.add_slot(0, Some(w.d_site), "Individual Therapy", 60, I, "In person", Some(w.b), None, None, None, Some("2026-09-01"), None).unwrap();
    r.set_slot_active(sid, false, Some("2026-09-10")).unwrap();
    let dates = |from: &str, to: &str| r.pending_slot_occurrences(from, to).unwrap().into_iter().map(|o| o.date).collect::<Vec<_>>();
    assert_eq!(dates("2026-09-01", "2026-11-30"), ["2026-09-07"], "paused: the Monday before the pause is still pending");
    r.set_slot_active(sid, true, None).unwrap();
    let sl = r.slots(false).unwrap().into_iter().find(|x| x.id == sid).unwrap();
    assert!(sl.active && sl.end_date.is_none());
    // the Mondays it was paused for (Sep 14 → before today) were skipped, not dumped back into To Confirm
    assert_eq!(dates("2026-09-01", "2026-11-30"), ["2026-09-07"]);
    // and it carries on from today
    let next = day::add(&day::today(), (0 - day::weekday(&day::today()) + 7) % 7);
    assert!(dates(&day::today(), &day::add(&day::today(), 7)).contains(&next));
}

#[test]
fn opening_never_creates_the_export_folder() {
    let dir = tmp("dirs");
    let cfg = config::AppConfig { data_dir: Some(dir.join("data").to_string_lossy().into()),
                                  export_dir: Some(dir.join("nowhere/exports").to_string_lossy().into()), ..Default::default() };
    cfg.ensure_dirs().unwrap();
    assert!(dir.join("data/backups").is_dir());
    assert!(!dir.join("nowhere").exists(), "the export folder is made at export time");
}
