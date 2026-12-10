//! Data access + validation. All writes go through here.

use crate::day;
use crate::error::{check, Error, Result};
use crate::model::*;
use crate::schema;
use crate::vocab::{self, HourCategory};
use rusqlite::{params, Connection, OptionalExtension, Row, ToSql};
use std::cell::Cell;
use std::collections::HashSet;

pub struct Repo {
    pub conn: Connection,
    depth: Cell<u32>,
}

// MARK: helpers

pub(crate) fn blank(s: Option<&str>) -> Option<String> {
    let s = s?;
    if s.trim().is_empty() { None } else { Some(s.to_string()) }
}

pub(crate) fn trim(s: &str) -> String { s.trim().to_string() }

pub(crate) fn iso_or_nil(s: Option<&str>) -> Result<Option<String>> {
    let Some(s) = blank(s) else { return Ok(None) };
    let d: String = s.chars().take(10).collect();
    check(day::is_valid(&d), format!("Invalid date: {s}"))?;
    Ok(Some(d))
}

fn constraint(e: Error, msg: String) -> Error { if e.is_constraint() { Error::Validation(msg) } else { e } }

impl Repo {
    pub fn new(conn: Connection) -> Repo { Repo { conn, depth: Cell::new(0) } }

    /// Open a database file (or ":memory:"), migrating it to the current schema.
    pub fn open(path: &str) -> Result<Repo> { Ok(Repo::new(schema::open(path)?)) }

    // MARK: low-level

    pub fn exec(&self, sql: &str) -> Result<()> { Ok(self.conn.execute_batch(sql)?) }

    /// Run a statement; returns the last inserted rowid.
    pub fn run(&self, sql: &str, args: &[&dyn ToSql]) -> Result<i64> {
        self.conn.execute(sql, args)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn query<T>(&self, sql: &str, args: &[&dyn ToSql], f: impl Fn(&Row) -> T) -> Result<Vec<T>> {
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map(args, |r| Ok(f(r)))?;
        Ok(rows.collect::<std::result::Result<Vec<T>, _>>()?)
    }

    pub fn one<T>(&self, sql: &str, args: &[&dyn ToSql], f: impl Fn(&Row) -> T) -> Result<Option<T>> {
        Ok(self.conn.query_row(sql, args, |r| Ok(f(r))).optional()?)
    }

    pub fn exists(&self, sql: &str, args: &[&dyn ToSql]) -> Result<bool> { Ok(self.one(sql, args, |_| ())?.is_some()) }

    pub fn scalar_int(&self, sql: &str, args: &[&dyn ToSql]) -> Result<i64> {
        Ok(self.one(sql, args, |r| col_int_idx(r))?.flatten().unwrap_or(0))
    }

    /// Atomic block. Nests via savepoints; rolls back on any error.
    pub fn tx<T>(&self, body: impl FnOnce() -> Result<T>) -> Result<T> {
        let depth = self.depth.get() + 1;
        self.depth.set(depth);
        let name = format!("sp{depth}");
        let result = (|| {
            self.exec(&format!("SAVEPOINT {name}"))?;
            match body() {
                Ok(v) => { self.exec(&format!("RELEASE {name}"))?; Ok(v) }
                Err(e) => {
                    let _ = self.exec(&format!("ROLLBACK TO {name}"));
                    let _ = self.exec(&format!("RELEASE {name}"));
                    Err(e)
                }
            }
        })();
        self.depth.set(depth - 1);
        result
    }

    // MARK: meta

    pub fn meta(&self, key: &str) -> Option<String> {
        self.one("SELECT value FROM meta WHERE key=?", &[&key], |r| col_str(r, "value")).ok().flatten().flatten()
    }

    pub fn set_meta(&self, key: &str, value: Option<&str>) -> Result<()> {
        self.run("INSERT INTO meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                 &[&key, &value])?;
        Ok(())
    }

    pub fn internship_start(&self, today: &str) -> String {
        if let Some(v) = self.meta("internship_start") { if day::is_valid(&v) { return v; } }
        let (y, m) = (day::year(today), day::month(today));
        format!("{:04}-07-01", if m >= 7 { y + 1 } else { y })
    }

    // MARK: sites

    pub fn sites(&self, active_only: bool) -> Result<Vec<Site>> {
        let q = format!("SELECT * FROM site{} ORDER BY name", if active_only { " WHERE active=1" } else { "" });
        self.query(&q, &[], Site::from_row)
    }

    fn validate_site(name: &str, setting_type: &str, degree: &str) -> Result<()> {
        check(blank(Some(name)).is_some(), "Site name is required.")?;
        check(vocab::SETTING_TYPES.contains(&setting_type), format!("Unknown setting type: '{setting_type}'"))?;
        check(vocab::DEGREES.contains(&degree), format!("Unknown degree program: '{degree}'"))
    }

    pub fn add_site(&self, name: &str, setting_type: &str, degree_program: &str, start_date: Option<&str>,
                    end_date: Option<&str>, notes: Option<&str>) -> Result<i64> {
        Self::validate_site(name, setting_type, degree_program)?;
        let (s, e) = (iso_or_nil(start_date)?, iso_or_nil(end_date)?);
        self.run("INSERT INTO site(name,setting_type,degree_program,start_date,end_date,notes) VALUES(?,?,?,?,?,?)",
                 &[&trim(name), &setting_type, &degree_program, &s, &e, &blank(notes)])
            .map_err(|e| constraint(e, format!("A site named '{}' already exists.", trim(name))))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_site(&self, id: i64, name: &str, setting_type: &str, degree_program: &str, start_date: Option<&str>,
                       end_date: Option<&str>, notes: Option<&str>, active: bool) -> Result<()> {
        Self::validate_site(name, setting_type, degree_program)?;
        let (s, e) = (iso_or_nil(start_date)?, iso_or_nil(end_date)?);
        self.run("UPDATE site SET name=?,setting_type=?,degree_program=?,start_date=?,end_date=?,notes=?,active=? WHERE id=?",
                 &[&trim(name), &setting_type, &degree_program, &s, &e, &blank(notes), &active, &id])
            .map_err(|e| constraint(e, format!("A site named '{}' already exists.", trim(name))))?;
        Ok(())
    }

    pub fn site_id_named(&self, name: &str) -> Option<i64> {
        self.one("SELECT id FROM site WHERE name=? COLLATE NOCASE", &[&trim(name)], |r| col_int(r, "id"))
            .ok().flatten().flatten()
    }

    // MARK: supervisors

    pub fn supervisors(&self, active_only: bool) -> Result<Vec<Supervisor>> {
        let q = format!("SELECT sv.*, s.name AS site_name,
            (SELECT COUNT(*) FROM entry e WHERE e.supervisor_id=sv.id AND e.planned=0) AS n_sessions,
            (SELECT COALESCE(SUM(minutes),0) FROM entry e WHERE e.supervisor_id=sv.id AND e.planned=0) AS minutes,
            (SELECT COALESCE(SUM(minutes),0) FROM entry e WHERE e.supervisor_id=sv.id AND e.planned=0
                AND e.activity='Individual Supervision') AS individual_minutes,
            (SELECT COALESCE(SUM(minutes),0) FROM entry e WHERE e.supervisor_id=sv.id AND e.planned=0
                AND e.activity='Group Supervision') AS group_minutes,
            (SELECT MAX(date) FROM entry e WHERE e.supervisor_id=sv.id AND e.planned=0) AS last_seen,
            (SELECT COUNT(*) FROM entry e WHERE e.supervisor_id=sv.id AND e.planned=1) AS n_planned
            FROM supervisor sv LEFT JOIN site s ON s.id = sv.site_id{} ORDER BY sv.name",
            if active_only { " WHERE sv.active=1" } else { "" });
        self.query(&q, &[], Supervisor::from_row)
    }

    pub fn add_supervisor(&self, name: &str, supervisor_type: &str, site_id: Option<i64>) -> Result<i64> {
        check(blank(Some(name)).is_some(), "Supervisor name is required.")?;
        check(vocab::SUPERVISOR_TYPES.contains(&supervisor_type), format!("Unknown supervisor type: '{supervisor_type}'"))?;
        self.run("INSERT INTO supervisor(name,supervisor_type,site_id) VALUES(?,?,?)", &[&trim(name), &supervisor_type, &site_id])
            .map_err(|e| constraint(e, format!("A supervisor named '{}' already exists.", trim(name))))
    }

    pub fn update_supervisor(&self, id: i64, name: &str, supervisor_type: &str, site_id: Option<i64>, active: bool) -> Result<()> {
        check(blank(Some(name)).is_some(), "Supervisor name is required.")?;
        check(vocab::SUPERVISOR_TYPES.contains(&supervisor_type), format!("Unknown supervisor type: '{supervisor_type}'"))?;
        self.run("UPDATE supervisor SET name=?,supervisor_type=?,site_id=?,active=? WHERE id=?",
                 &[&trim(name), &supervisor_type, &site_id, &active, &id])
            .map_err(|e| constraint(e, format!("A supervisor named '{}' already exists.", trim(name))))?;
        Ok(())
    }

    // MARK: clients

    fn validate_client(&self, c: &ClientInput) -> Result<()> {
        check(blank(Some(&c.code)).is_some(), "Client code is required.")?;
        let site_ok = match c.site_id { Some(s) => self.exists("SELECT 1 FROM site WHERE id=?", &[&s]).unwrap_or(false), None => false };
        check(site_ok, "Client needs a valid site.")?;
        check(vocab::CLIENT_AGES.contains(&c.age_group.as_str()), format!("Unknown age group: '{}'", c.age_group))?;
        check(c.race.as_deref().is_none_or(|r| vocab::RACES.contains(&r)),
              format!("Unknown race/ethnicity: '{}'", c.race.as_deref().unwrap_or("")))?;
        check(c.gender.as_deref().is_none_or(|g| vocab::GENDERS.contains(&g)),
              format!("Unknown gender: '{}'", c.gender.as_deref().unwrap_or("")))?;
        check(c.orientation.as_deref().is_none_or(|o| vocab::ORIENTATIONS.contains(&o)),
              format!("Unknown sexual orientation: '{}'", c.orientation.as_deref().unwrap_or("")))?;
        for d in &c.disabilities {
            check(vocab::DISABILITIES.contains(&d.as_str()), format!("Unknown disability: '{d}'"))?;
        }
        Ok(())
    }

    fn normalized_client(c: &ClientInput) -> ClientInput {
        let mut c = c.clone();
        c.race = blank(c.race.as_deref());
        c.gender = blank(c.gender.as_deref());
        c.orientation = blank(c.orientation.as_deref());
        let mut seen = HashSet::new();
        c.disabilities.retain(|d| seen.insert(d.clone()));
        c
    }

    fn insert_client(&self, input: &ClientInput) -> Result<i64> {
        let c = Self::normalized_client(input);
        self.validate_client(&c)?;
        let opened = iso_or_nil(c.opened_on.as_deref())?;
        let cid = self.run("INSERT INTO client(code,site_id,age_group,race,gender,orientation,notes,opened_on,kind) VALUES(?,?,?,?,?,?,?,?,?)",
                           &[&trim(&c.code), &c.site_id, &c.age_group, &c.race, &c.gender, &c.orientation,
                             &blank(c.notes.as_deref()), &opened, &c.kind.raw()])
            .map_err(|e| constraint(e, format!("Client code '{}' already exists.", c.code)))?;
        for d in &c.disabilities {
            self.run("INSERT INTO client_disability(client_id,disability) VALUES(?,?)", &[&cid, d])?;
        }
        Ok(cid)
    }

    pub fn add_client(&self, c: &ClientInput) -> Result<i64> { self.tx(|| self.insert_client(c)) }

    /// Insert many clients atomically: all succeed or none do.
    pub fn add_clients_bulk(&self, rows: &[ClientInput]) -> Result<Vec<i64>> {
        self.tx(|| {
            rows.iter().enumerate().map(|(i, r)| {
                self.insert_client(r).map_err(|e| match e {
                    Error::Validation(m) => Error::Validation(format!("Row {}: {m}", i + 1)),
                    o => o,
                })
            }).collect()
        })
    }

    pub fn update_client(&self, id: i64, input: &ClientInput) -> Result<()> {
        let c = Self::normalized_client(input);
        self.validate_client(&c)?;
        self.tx(|| {
            let opened = iso_or_nil(c.opened_on.as_deref())?;
            self.run("UPDATE client SET code=?,site_id=?,age_group=?,race=?,gender=?,orientation=?,notes=?,opened_on=?,kind=? WHERE id=?",
                     &[&trim(&c.code), &c.site_id, &c.age_group, &c.race, &c.gender, &c.orientation,
                       &blank(c.notes.as_deref()), &opened, &c.kind.raw(), &id])
                .map_err(|e| constraint(e, format!("Client code '{}' already exists.", c.code)))?;
            self.run("DELETE FROM client_disability WHERE client_id=?", &[&id])?;
            for d in &c.disabilities {
                self.run("INSERT INTO client_disability(client_id,disability) VALUES(?,?)", &[&id, d])?;
            }
            Ok(())
        })
    }

    /// Mark a client's case closed. Their recurring sessions end on the same date.
    pub fn close_client(&self, id: i64, closed_on: Option<&str>, note: Option<&str>) -> Result<()> {
        let closed = iso_or_nil(closed_on)?.unwrap_or_else(day::today);
        self.tx(|| {
            self.run("UPDATE client SET closed_on=?, closure_note=? WHERE id=?", &[&closed, &blank(note), &id])?;
            self.run("UPDATE slot SET active=0, end_date=? WHERE client_id=? AND active=1", &[&closed, &id])?;
            Ok(())
        })
    }

    /// What deleting would remove (sessions, minutes, reports) — for the confirmation message.
    pub fn deletion_impact(&self, client_id: Option<i64>, group_id: Option<i64>) -> Result<(i64, i64, i64)> {
        let col = if client_id.is_some() { "client_id" } else { "group_id" };
        let id = client_id.or(group_id);
        let (n, m) = self.one(&format!("SELECT COUNT(*) AS n, COALESCE(SUM(minutes),0) AS m FROM entry WHERE {col}=?"),
                              &[&id], |r| (col_int(r, "n").unwrap_or(0), col_int(r, "m").unwrap_or(0)))?.unwrap_or((0, 0));
        let reps = match client_id {
            Some(c) => self.scalar_int("SELECT COUNT(*) FROM report WHERE client_id=?", &[&c])?,
            None => 0,
        };
        Ok((n, m, reps))
    }

    /// Permanently delete a client and everything logged for them
    /// (sessions, reports, recurring slots, demographics). Use close_client to keep hours.
    pub fn delete_client(&self, id: i64) -> Result<()> {
        self.tx(|| {
            self.run("DELETE FROM entry WHERE client_id=?", &[&id])?;
            self.run("DELETE FROM report WHERE client_id=?", &[&id])?;
            self.run("DELETE FROM slot WHERE client_id=?", &[&id])?;
            self.run("DELETE FROM client WHERE id=?", &[&id])?;
            Ok(())
        })
    }

    /// Permanently delete a group/family/couple and its sessions and recurring slots.
    pub fn delete_group(&self, id: i64) -> Result<()> {
        self.tx(|| {
            self.run("DELETE FROM entry WHERE group_id=?", &[&id])?;
            self.run("DELETE FROM slot WHERE group_id=?", &[&id])?;
            self.run("DELETE FROM client_group WHERE id=?", &[&id])?;
            Ok(())
        })
    }

    pub fn reopen_client(&self, id: i64) -> Result<()> {
        self.run("UPDATE client SET closed_on=NULL, closure_note=NULL WHERE id=?", &[&id])?;
        Ok(())
    }

    const CLIENT_SELECT: &'static str = "
        SELECT c.*, s.name AS site_name, s.degree_program AS degree,
        (SELECT group_concat(disability, '; ') FROM client_disability d WHERE d.client_id=c.id) AS disabilities,
        (SELECT COUNT(*) FROM entry e WHERE e.client_id=c.id AND e.planned=0) AS n_sessions,
        (SELECT COALESCE(SUM(minutes),0) FROM entry e WHERE e.client_id=c.id AND e.planned=0) AS minutes,
        (SELECT MAX(date) FROM entry e WHERE e.client_id=c.id AND e.planned=0) AS last_seen,
        (SELECT COUNT(*) FROM entry e WHERE e.client_id=c.id AND e.planned=1) AS n_planned,
        CASE WHEN EXISTS (SELECT 1 FROM entry e WHERE e.client_id=c.id AND e.category='intervention') THEN 'therapy'
             WHEN EXISTS (SELECT 1 FROM entry e WHERE e.client_id=c.id AND e.category='assessment') THEN 'assessment'
             ELSE c.kind END AS effective_kind
        FROM client c JOIN site s ON s.id=c.site_id";

    pub fn clients(&self, open_only: bool) -> Result<Vec<Client>> {
        let q = format!("{}{} ORDER BY c.code COLLATE NOCASE", Self::CLIENT_SELECT,
                        if open_only { " WHERE c.closed_on IS NULL" } else { "" });
        self.query(&q, &[], Client::from_row)
    }

    pub fn client(&self, id: i64) -> Result<Option<Client>> {
        self.one(&format!("{} WHERE c.id=?", Self::CLIENT_SELECT), &[&id], Client::from_row)
    }

    pub fn existing_client_codes(&self) -> Result<HashSet<String>> {
        Ok(self.query("SELECT code FROM client", &[], |r| col_str(r, "code"))?.into_iter().flatten()
            .map(|c| c.to_lowercase()).collect())
    }

    // MARK: groups

    fn validate_group(name: &str, group_type: &str, site_id: Option<i64>, age: Option<&str>) -> Result<()> {
        check(blank(Some(name)).is_some(), "Group name is required.")?;
        check(vocab::GROUP_TYPES.contains(&group_type), format!("Unknown group type: '{group_type}'"))?;
        check(site_id.is_some(), "Group needs a site.")?;
        check(age.is_none_or(|a| vocab::GROUP_AGES.contains(&a)), format!("Unknown group age: '{}'", age.unwrap_or("")))
    }

    pub fn add_group(&self, name: &str, group_type: &str, site_id: Option<i64>, age_group: Option<&str>,
                     notes: Option<&str>) -> Result<i64> {
        let age = blank(age_group);
        Self::validate_group(name, group_type, site_id, age.as_deref())?;
        self.run("INSERT INTO client_group(name,group_type,site_id,age_group,notes) VALUES(?,?,?,?,?)",
                 &[&trim(name), &group_type, &site_id, &age, &blank(notes)])
            .map_err(|e| constraint(e, format!("Group '{name}' already exists.")))
    }

    pub fn update_group(&self, id: i64, name: &str, group_type: &str, site_id: Option<i64>, age_group: Option<&str>,
                        notes: Option<&str>) -> Result<()> {
        let age = blank(age_group);
        Self::validate_group(name, group_type, site_id, age.as_deref())?;
        self.tx(|| {
            self.run("UPDATE client_group SET name=?,group_type=?,site_id=?,age_group=?,notes=? WHERE id=?",
                     &[&trim(name), &group_type, &site_id, &age, &blank(notes), &id])
                .map_err(|e| constraint(e, format!("Group '{name}' already exists.")))?;
            self.switch_sessions(id, group_type)
        })
    }

    /// The group's sessions are filed under the kind of therapy its type says (AAPI counts
    /// hours by that), so a new type carries over to logged, planned and recurring sessions.
    fn switch_sessions(&self, group_id: i64, group_type: &str) -> Result<()> {
        let Some(activity) = vocab::group_activity_for(group_type) else { return Ok(()) };
        let [a, b] = Self::other_group_activities(activity);
        self.run("UPDATE entry SET activity=?, updated_at=datetime('now') WHERE group_id=? AND activity IN (?,?)",
                 &[&activity, &group_id, &a, &b])?;
        self.run("UPDATE slot SET activity=? WHERE group_id=? AND activity IN (?,?)", &[&activity, &group_id, &a, &b])?;
        Ok(())
    }

    /// How many (sessions, recurring sessions) saving the group as `group_type` would switch over.
    pub fn sessions_to_switch(&self, group_id: i64, group_type: &str) -> Result<(i64, i64)> {
        let Some(activity) = vocab::group_activity_for(group_type) else { return Ok((0, 0)) };
        let [a, b] = Self::other_group_activities(activity);
        let count = |table: &str| self.scalar_int(
            &format!("SELECT COUNT(*) FROM {table} WHERE group_id=? AND activity IN (?,?)"), &[&group_id, &a, &b]);
        Ok((count("entry")?, count("slot")?))
    }

    /// The two group activities that belong to the other group types.
    fn other_group_activities(activity: &str) -> [&'static str; 2] {
        let mut others = vocab::GROUP_SERVICE_TO_GROUP_TYPE.iter().map(|(a, _)| *a).filter(|a| *a != activity);
        [others.next().unwrap_or(""), others.next().unwrap_or("")]
    }

    // MARK: group, family and couple members (not clients; counted only in AAPI demographics)

    fn normalized_member(input: &GroupMemberInput) -> Result<GroupMemberInput> {
        let mut m = input.clone();
        m.initials = trim(&m.initials);
        m.age_group = blank(m.age_group.as_deref());
        m.race = blank(m.race.as_deref());
        m.gender = blank(m.gender.as_deref());
        m.orientation = blank(m.orientation.as_deref());
        m.notes = blank(m.notes.as_deref());
        let mut seen = HashSet::new();
        m.disabilities.retain(|d| seen.insert(d.clone()));
        check(!m.initials.is_empty(), "Member initials are required.")?;
        check(m.age_group.as_deref().is_none_or(|a| vocab::CLIENT_AGES.contains(&a)),
              format!("Unknown age group: '{}'", m.age_group.as_deref().unwrap_or("")))?;
        check(m.race.as_deref().is_none_or(|r| vocab::RACES.contains(&r)),
              format!("Unknown race/ethnicity: '{}'", m.race.as_deref().unwrap_or("")))?;
        check(m.gender.as_deref().is_none_or(|g| vocab::GENDERS.contains(&g)),
              format!("Unknown gender: '{}'", m.gender.as_deref().unwrap_or("")))?;
        check(m.orientation.as_deref().is_none_or(|o| vocab::ORIENTATIONS.contains(&o)),
              format!("Unknown sexual orientation: '{}'", m.orientation.as_deref().unwrap_or("")))?;
        for d in &m.disabilities {
            check(vocab::DISABILITIES.contains(&d.as_str()), format!("Unknown disability: '{d}'"))?;
        }
        Ok(m)
    }

    fn set_member_disabilities(&self, id: i64, values: &[String]) -> Result<()> {
        self.run("DELETE FROM group_member_disability WHERE member_id=?", &[&id])?;
        for d in values {
            self.run("INSERT INTO group_member_disability(member_id,disability) VALUES(?,?)", &[&id, d])?;
        }
        Ok(())
    }

    pub fn add_member(&self, group_id: i64, input: &GroupMemberInput) -> Result<i64> {
        let m = Self::normalized_member(input)?;
        check(self.group(group_id)?.is_some(), "That group no longer exists.")?;
        self.tx(|| {
            let id = self.run("INSERT INTO group_member(group_id,initials,age_group,race,gender,orientation,notes) VALUES(?,?,?,?,?,?,?)",
                              &[&group_id, &m.initials, &m.age_group, &m.race, &m.gender, &m.orientation, &m.notes])
                .map_err(|e| constraint(e, format!("'{}' is already in this group.", m.initials)))?;
            self.set_member_disabilities(id, &m.disabilities)?;
            Ok(id)
        })
    }

    pub fn update_member(&self, id: i64, input: &GroupMemberInput) -> Result<()> {
        let m = Self::normalized_member(input)?;
        self.tx(|| {
            self.run("UPDATE group_member SET initials=?,age_group=?,race=?,gender=?,orientation=?,notes=? WHERE id=?",
                     &[&m.initials, &m.age_group, &m.race, &m.gender, &m.orientation, &m.notes, &id])
                .map_err(|e| constraint(e, format!("'{}' is already in this group.", m.initials)))?;
            self.set_member_disabilities(id, &m.disabilities)
        })
    }

    pub fn delete_member(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM group_member WHERE id=?", &[&id])?;
        Ok(())
    }

    /// Members of one group, or of every group when `group_id` is None.
    pub fn members(&self, group_id: Option<i64>) -> Result<Vec<GroupMember>> {
        let q = "SELECT m.*,
            (SELECT group_concat(disability, '; ') FROM group_member_disability d WHERE d.member_id=m.id) AS disabilities
            FROM group_member m WHERE ?1 IS NULL OR m.group_id=?1
            ORDER BY m.initials COLLATE NOCASE";
        self.query(q, &[&group_id], GroupMember::from_row)
    }

    pub fn close_group(&self, id: i64, closed_on: Option<&str>, note: Option<&str>) -> Result<()> {
        let closed = iso_or_nil(closed_on)?.unwrap_or_else(day::today);
        self.tx(|| {
            self.run("UPDATE client_group SET closed_on=?, closure_note=? WHERE id=?", &[&closed, &blank(note), &id])?;
            self.run("UPDATE slot SET active=0, end_date=? WHERE group_id=? AND active=1", &[&closed, &id])?;
            Ok(())
        })
    }

    pub fn reopen_group(&self, id: i64) -> Result<()> {
        self.run("UPDATE client_group SET closed_on=NULL, closure_note=NULL WHERE id=?", &[&id])?;
        Ok(())
    }

    const GROUP_SELECT: &'static str = "
        SELECT g.*, s.name AS site_name, s.degree_program AS degree,
        (SELECT COUNT(*) FROM entry e WHERE e.group_id=g.id AND e.planned=0) AS n_sessions,
        (SELECT COALESCE(SUM(minutes),0) FROM entry e WHERE e.group_id=g.id AND e.planned=0) AS minutes,
        (SELECT MAX(date) FROM entry e WHERE e.group_id=g.id AND e.planned=0) AS last_seen,
        (SELECT COUNT(*) FROM entry e WHERE e.group_id=g.id AND e.planned=1) AS n_planned
        FROM client_group g JOIN site s ON s.id=g.site_id";

    pub fn groups(&self, open_only: bool) -> Result<Vec<ClientGroup>> {
        let q = format!("{}{} ORDER BY g.name COLLATE NOCASE", Self::GROUP_SELECT,
                        if open_only { " WHERE g.closed_on IS NULL" } else { "" });
        self.query(&q, &[], ClientGroup::from_row)
    }

    pub fn group(&self, id: i64) -> Result<Option<ClientGroup>> {
        self.one(&format!("{} WHERE g.id=?", Self::GROUP_SELECT), &[&id], ClientGroup::from_row)
    }

    // MARK: instruments

    pub fn instruments(&self, active_only: bool) -> Result<Vec<Instrument>> {
        let q = format!("SELECT * FROM instrument{} ORDER BY name COLLATE NOCASE", if active_only { " WHERE active=1" } else { "" });
        self.query(&q, &[], Instrument::from_row)
    }

    pub fn add_instrument(&self, name: &str) -> Result<i64> {
        check(blank(Some(name)).is_some(), "Instrument name is required.")?;
        if let Some(id) = self.one("SELECT id FROM instrument WHERE name=? COLLATE NOCASE", &[&trim(name)], |r| col_int(r, "id"))?.flatten() {
            return Ok(id);
        }
        self.run("INSERT INTO instrument(name) VALUES(?)", &[&trim(name)])
    }

    pub fn update_instrument(&self, id: i64, name: &str, active: bool) -> Result<()> {
        check(blank(Some(name)).is_some(), "Instrument name is required.")?;
        self.run("UPDATE instrument SET name=?, active=? WHERE id=?", &[&trim(name), &active, &id])
            .map_err(|e| constraint(e, "An instrument with that name already exists.".into()))?;
        Ok(())
    }

    // MARK: entries

    pub fn validate_entry(&self, e: &EntryInput) -> Result<()> {
        check(vocab::activities(e.category).contains(&e.activity.as_str()),
              format!("'{}' is not a valid {} activity.", e.activity, e.category.raw()))?;
        check(e.minutes > 0, "Duration must be more than 0 minutes.")?;
        check(e.minutes <= 24 * 60, "Duration can't exceed 24 hours.")?;
        check(e.site_id.is_some(), "Site is required.")?;
        check(vocab::MODALITIES.contains(&e.modality.as_str()), format!("Unknown modality: '{}'", e.modality))?;
        check(day::is_valid(&e.date), "Date is required.")?;
        check(!(e.client_id.is_some() && e.group_id.is_some()), "Pick a client or a group, not both.")?;

        match e.category {
            HourCategory::Intervention => {
                if let Some(gtype) = vocab::group_type_for(&e.activity) {
                    check(e.group_id.is_some(), format!("{} must be logged to a {gtype} group.", e.activity))?;
                    let row = self.one("SELECT group_type FROM client_group WHERE id=?", &[&e.group_id], |r| col_str(r, "group_type"))?.flatten();
                    check(row.as_deref() == Some(gtype), format!("{} must be logged to a group of type {gtype}.", e.activity))?;
                } else {
                    check(e.group_id.is_none(), format!("{} is logged to an individual client, not a group.", e.activity))?;
                    if !vocab::no_client_ok(&e.activity) {
                        check(e.client_id.is_some(), format!("{} needs a client.", e.activity))?;
                    }
                }
            }
            HourCategory::Assessment => {
                check(e.client_id.is_some(), "Assessment sessions need a client.")?;
                check(e.purpose.as_deref().is_some_and(|p| vocab::ASSESSMENT_PURPOSES.contains(&p)),
                      "Pick a purpose (Clinical or Research).")?;
            }
            HourCategory::Supervision => {
                check(e.supervisor_id.is_some(), "Supervision needs a supervisor.")?;
                check(e.client_id.is_none() && e.group_id.is_none(), "Supervision isn't logged to a client.")?;
            }
            HourCategory::Support => {
                check(e.group_id.is_none(), "Support hours aren't logged to a group.")?;
            }
        }
        if vocab::needs_specify(&e.activity) {
            check(blank(e.specify.as_deref()).is_some(), format!("{} needs a short description.", e.activity))?;
        }
        Ok(())
    }

    fn normalized_entry(input: &EntryInput) -> EntryInput {
        let mut e = input.clone();
        e.date = e.date.chars().take(10).collect();
        if e.category == HourCategory::Assessment {
            if e.purpose.is_none() { e.purpose = Some("Clinical".into()); }
        } else {
            e.purpose = None;
            e.instrument_ids.clear();
        }
        if e.category != HourCategory::Supervision { e.supervisor_id = None; }
        let mut seen = HashSet::new();
        e.instrument_ids.retain(|i| seen.insert(*i));
        e
    }

    pub fn add_entry(&self, input: &EntryInput) -> Result<i64> {
        let e = Self::normalized_entry(input);
        self.validate_entry(&e)?;
        self.tx(|| {
            let planned = e.date > day::today();
            let id = self.run("INSERT INTO entry(date,site_id,category,activity,minutes,modality,client_id,group_id,supervisor_id,purpose,specify,note,slot_id,batch_id,planned) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                              &[&e.date, &e.site_id, &e.category.raw(), &e.activity, &e.minutes, &e.modality,
                                &e.client_id, &e.group_id, &e.supervisor_id, &e.purpose, &blank(e.specify.as_deref()),
                                &blank(e.note.as_deref()), &e.slot_id, &e.batch_id, &planned])?;
            for i in &e.instrument_ids {
                self.run("INSERT INTO entry_instrument(entry_id,instrument_id) VALUES(?,?)", &[&id, i])?;
            }
            Ok(id)
        })
    }

    /// Insert many sessions atomically (batch add): all succeed or none do.
    /// They share a batch id so they can be found and edited together later.
    pub fn add_entries_bulk(&self, inputs: &[EntryInput]) -> Result<Vec<i64>> {
        let batch = if inputs.len() > 1 { Some(uuid::Uuid::new_v4().to_string().to_uppercase()) } else { None };
        self.tx(|| {
            inputs.iter().enumerate().map(|(i, input)| {
                let mut e = input.clone();
                e.batch_id = batch.clone();
                self.add_entry(&e).map_err(|err| match err {
                    Error::Validation(m) => Error::Validation(format!("Session {} ({}): {m}", i + 1, e.date)),
                    o => o,
                })
            }).collect()
        })
    }

    /// Dates on which this client/group already has an entry (to flag likely duplicates).
    pub fn logged_dates(&self, client_id: Option<i64>, group_id: Option<i64>) -> Result<HashSet<String>> {
        let (col, id) = match (client_id, group_id) {
            (Some(c), _) => ("client_id", c),
            (None, Some(g)) => ("group_id", g),
            _ => return Ok(HashSet::new()),
        };
        Ok(self.query(&format!("SELECT DISTINCT date FROM entry WHERE {col}=?"), &[&id], |r| col_str(r, "date"))?
            .into_iter().flatten().collect())
    }

    pub fn update_entry(&self, id: i64, input: &EntryInput) -> Result<()> {
        let e = Self::normalized_entry(input);
        self.validate_entry(&e)?;
        self.tx(|| {
            let future = e.date > day::today();
            self.run("UPDATE entry SET date=?,site_id=?,category=?,activity=?,minutes=?,modality=?,client_id=?,group_id=?,supervisor_id=?,purpose=?,specify=?,note=?,planned=CASE WHEN ? THEN 1 WHEN ? IS NOT NULL THEN ? ELSE planned END,updated_at=datetime('now') WHERE id=?",
                     &[&e.date, &e.site_id, &e.category.raw(), &e.activity, &e.minutes, &e.modality, &e.client_id,
                       &e.group_id, &e.supervisor_id, &e.purpose, &blank(e.specify.as_deref()), &blank(e.note.as_deref()),
                       &future, &e.planned, &e.planned, &id])?;
            self.run("DELETE FROM entry_instrument WHERE entry_id=?", &[&id])?;
            for i in &e.instrument_ids {
                self.run("INSERT INTO entry_instrument(entry_id,instrument_id) VALUES(?,?)", &[&id, i])?;
            }
            Ok(())
        })
    }

    pub fn delete_entry(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM entry WHERE id=?", &[&id])?;
        Ok(())
    }

    /// Change the same fields on many entries at once (atomic; every result is validated).
    pub fn update_entries(&self, ids: &[i64], changes: &EntryChanges) -> Result<()> {
        self.tx(|| {
            for &id in ids {
                let Some(e) = self.entry(id)? else { continue };
                let mut input = EntryInput::from_entry(&e, self.entry_instrument_ids(id)?);
                changes.apply(&mut input);
                self.update_entry(id, &input).map_err(|err| match err {
                    Error::Validation(m) => Error::Validation(format!("{} session: {m}", day::medium(&e.date))),
                    o => o,
                })?;
            }
            Ok(())
        })
    }

    /// Ids of every entry in the same batch.
    pub fn batch_entry_ids(&self, batch_id: &str) -> Result<Vec<i64>> {
        Ok(self.query("SELECT id FROM entry WHERE batch_id=? ORDER BY date", &[&batch_id], |r| col_int(r, "id"))?
            .into_iter().flatten().collect())
    }

    pub(crate) const ENTRY_SELECT: &'static str = "
        SELECT ef.*, (SELECT group_concat(i.name, ', ') FROM entry_instrument ei
        JOIN instrument i ON i.id=ei.instrument_id WHERE ei.entry_id=ef.id) AS instruments,
        (SELECT COUNT(*) FROM entry b WHERE b.batch_id = ef.batch_id) AS batch_size
        FROM entry_full ef";

    pub fn entry(&self, id: i64) -> Result<Option<Entry>> {
        self.one(&format!("{} WHERE id=?", Self::ENTRY_SELECT), &[&id], Entry::from_row)
    }

    pub fn entry_instrument_ids(&self, entry_id: i64) -> Result<Vec<i64>> {
        Ok(self.query("SELECT instrument_id FROM entry_instrument WHERE entry_id=?", &[&entry_id], |r| col_int(r, "instrument_id"))?
            .into_iter().flatten().collect())
    }

    /// Newest first. Every filter is optional.
    pub fn entries(&self, f: &EntryFilter) -> Result<Vec<Entry>> {
        let mut wh: Vec<&str> = vec![];
        let mut args: Vec<&dyn ToSql> = vec![];
        if let Some(c) = &f.client_id { wh.push("client_id=?"); args.push(c); }
        if let Some(s) = &f.supervisor_id { wh.push("supervisor_id=?"); args.push(s); }
        if let Some(g) = &f.group_id { wh.push("group_id=?"); args.push(g); }
        if let Some(s) = &f.since { wh.push("date>=?"); args.push(s); }
        if let Some(u) = &f.until { wh.push("date<=?"); args.push(u); }
        let mut q = Self::ENTRY_SELECT.to_string();
        if !wh.is_empty() { q += &format!(" WHERE {}", wh.join(" AND ")); }
        q += " ORDER BY date DESC, id DESC";
        if let Some(l) = f.limit { q += &format!(" LIMIT {l}"); }
        self.query(&q, &args, Entry::from_row)
    }

    pub fn last_entry(&self, client_id: Option<i64>, group_id: Option<i64>, supervisor_id: Option<i64>) -> Result<Option<Entry>> {
        let (col, val) = match (client_id, group_id, supervisor_id) {
            (Some(c), _, _) => ("client_id", c),
            (None, Some(g), _) => ("group_id", g),
            (None, None, Some(s)) => ("supervisor_id", s),
            _ => return Ok(None),
        };
        self.one(&format!("{} WHERE {col}=? ORDER BY date DESC, id DESC LIMIT 1", Self::ENTRY_SELECT), &[&val], Entry::from_row)
    }

    /// Clients/groups ordered by most recently logged (for the quick-log picker).
    pub fn recent_targets(&self, limit: i64) -> Result<Vec<Who>> {
        Ok(self.query("
            SELECT CASE WHEN client_id IS NOT NULL THEN 'client' ELSE 'group' END AS kind,
            COALESCE(client_id, group_id) AS tid, MAX(date || printf('%010d', id)) AS k
            FROM entry WHERE client_id IS NOT NULL OR group_id IS NOT NULL
            GROUP BY kind, tid ORDER BY k DESC LIMIT ?", &[&limit], |r| {
            let tid = col_int(r, "tid")?;
            Some(if col_str(r, "kind").as_deref() == Some("client") { Who::Client(tid) } else { Who::Group(tid) })
        })?.into_iter().flatten().collect())
    }

    pub fn days_since_last_entry(&self, today: &str) -> Option<i64> {
        let d = self.one("SELECT MAX(date) AS d FROM entry WHERE planned=0", &[], |r| col_str(r, "d")).ok()??;
        Some(day::between(&d?, today))
    }

    // MARK: planned (future) sessions

    /// Planned sessions whose date has arrived — waiting to be confirmed.
    pub fn due_planned(&self, today: &str) -> Result<Vec<Entry>> {
        self.query(&format!("{} WHERE planned=1 AND date<=? ORDER BY date, id", Self::ENTRY_SELECT), &[&today], Entry::from_row)
    }

    /// Planned sessions still in the future.
    pub fn upcoming_planned_count(&self, today: &str) -> i64 {
        self.scalar_int("SELECT COUNT(*) FROM entry WHERE planned=1 AND date>?", &[&today]).unwrap_or(0)
    }

    /// It happened: count it. Only once its date has arrived.
    pub fn confirm_planned(&self, ids: &[i64], today: &str) -> Result<()> {
        self.tx(|| {
            for id in ids {
                self.run("UPDATE entry SET planned=0, updated_at=datetime('now') WHERE id=? AND date<=?", &[id, &today])?;
            }
            Ok(())
        })
    }

    /// Counted (non-planned) totals: (count, minutes).
    pub fn totals(&self) -> (i64, i64) {
        self.one("SELECT COUNT(*) AS n, COALESCE(SUM(minutes),0) AS m FROM entry WHERE planned=0", &[],
                 |r| (col_int(r, "n").unwrap_or(0), col_int(r, "m").unwrap_or(0))).ok().flatten().unwrap_or((0, 0))
    }

    /// Intervention + assessment minutes, all time (counted only).
    pub fn direct_minutes(&self) -> i64 {
        self.scalar_int("SELECT COALESCE(SUM(minutes),0) FROM entry WHERE planned = 0 AND category IN ('intervention','assessment')", &[])
            .unwrap_or(0)
    }

    // MARK: reports

    pub fn add_report(&self, client_id: Option<i64>, date: &str, report_type: &str, purpose: &str,
                      note: Option<&str>, instrument_ids: &[i64]) -> Result<i64> {
        check(client_id.is_some(), "Report needs a client.")?;
        check(vocab::REPORT_TYPES.contains(&report_type), format!("Unknown report type: '{report_type}'"))?;
        check(vocab::ASSESSMENT_PURPOSES.contains(&purpose), format!("Unknown purpose: '{purpose}'"))?;
        let d = iso_or_nil(Some(date))?;
        check(d.is_some(), "Date is required.")?;
        self.tx(|| {
            let rid = self.run("INSERT INTO report(client_id,date,report_type,purpose,note) VALUES(?,?,?,?,?)",
                               &[&client_id, &d, &report_type, &purpose, &blank(note)])?;
            let mut seen = HashSet::new();
            for i in instrument_ids.iter().filter(|i| seen.insert(**i)) {
                self.run("INSERT INTO report_instrument(report_id,instrument_id) VALUES(?,?)", &[&rid, i])?;
            }
            Ok(rid)
        })
    }

    pub fn delete_report(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM report WHERE id=?", &[&id])?;
        Ok(())
    }

    pub fn update_report(&self, id: i64, date: &str, report_type: &str, purpose: &str, note: Option<&str>,
                         instrument_ids: &[i64]) -> Result<()> {
        check(vocab::REPORT_TYPES.contains(&report_type), format!("Unknown report type: '{report_type}'"))?;
        check(vocab::ASSESSMENT_PURPOSES.contains(&purpose), format!("Unknown purpose: '{purpose}'"))?;
        let d = iso_or_nil(Some(date))?;
        check(d.is_some(), "Date is required.")?;
        self.tx(|| {
            self.run("UPDATE report SET date=?, report_type=?, purpose=?, note=? WHERE id=?",
                     &[&d, &report_type, &purpose, &blank(note), &id])?;
            self.run("DELETE FROM report_instrument WHERE report_id=?", &[&id])?;
            let mut seen = HashSet::new();
            for i in instrument_ids.iter().filter(|i| seen.insert(**i)) {
                self.run("INSERT INTO report_instrument(report_id,instrument_id) VALUES(?,?)", &[&id, i])?;
            }
            Ok(())
        })
    }

    pub fn report_instrument_ids(&self, report_id: i64) -> Result<Vec<i64>> {
        Ok(self.query("SELECT instrument_id FROM report_instrument WHERE report_id=?", &[&report_id], |r| col_int(r, "instrument_id"))?
            .into_iter().flatten().collect())
    }

    /// Date of the earliest counted session (for an "all time" chart range).
    pub fn first_entry_date(&self) -> Option<String> {
        self.one("SELECT MIN(date) AS d FROM entry WHERE planned=0", &[], |r| col_str(r, "d")).ok().flatten().flatten()
    }

    pub fn reports(&self, client_id: Option<i64>) -> Result<Vec<Report>> {
        let mut q = "SELECT r.*, c.code AS client_code, c.age_group, s.degree_program AS degree,
            (SELECT group_concat(i.name, ', ') FROM report_instrument ri
             JOIN instrument i ON i.id=ri.instrument_id WHERE ri.report_id=r.id) AS instruments
            FROM report r JOIN client c ON c.id=r.client_id JOIN site s ON s.id=c.site_id".to_string();
        let mut args: Vec<&dyn ToSql> = vec![];
        if let Some(c) = &client_id { q += " WHERE r.client_id=?"; args.push(c); }
        q += " ORDER BY r.date DESC";
        self.query(&q, &args, Report::from_row)
    }

    pub fn instruments_used(&self, client_id: i64) -> Result<Vec<i64>> {
        Ok(self.query("SELECT DISTINCT ei.instrument_id FROM entry_instrument ei JOIN entry e ON e.id=ei.entry_id WHERE e.client_id=?",
                      &[&client_id], |r| col_int(r, "instrument_id"))?.into_iter().flatten().collect())
    }

    // MARK: recurring slots

    #[allow(clippy::too_many_arguments)]
    pub fn add_slot(&self, weekday: i64, site_id: Option<i64>, activity: &str, minutes: i64, category: HourCategory,
                    modality: &str, client_id: Option<i64>, group_id: Option<i64>, supervisor_id: Option<i64>,
                    time: Option<&str>, start_date: Option<&str>, end_date: Option<&str>) -> Result<i64> {
        check((0..=6).contains(&weekday), "Weekday must be 0-6.")?;
        let start = iso_or_nil(start_date)?.unwrap_or_else(day::today);
        let mut probe = EntryInput::new(&start, site_id, category, activity, minutes);
        probe.modality = modality.into();
        probe.client_id = client_id;
        probe.group_id = group_id;
        probe.supervisor_id = supervisor_id;
        probe.purpose = if category == HourCategory::Assessment { Some("Clinical".into()) } else { None };
        probe.specify = if vocab::needs_specify(activity) { Some("recurring".into()) } else { None };
        self.validate_entry(&probe)?;
        let end = iso_or_nil(end_date)?;
        self.run("INSERT INTO slot(weekday,time,site_id,category,activity,minutes,modality,client_id,group_id,supervisor_id,start_date,end_date) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                 &[&weekday, &blank(time), &site_id, &category.raw(), &activity, &minutes, &modality, &client_id,
                   &group_id, &supervisor_id, &start, &end])
    }

    /// Pause or resume a recurring session. Pausing records the date (so occurrences before it stay
    /// in To Confirm); resuming skips the dates it was paused for, so they don't all come back at once.
    pub fn set_slot_active(&self, id: i64, active: bool, end_date: Option<&str>) -> Result<()> {
        let Some(sl) = self.one("SELECT * FROM slot WHERE id=?", &[&id], Slot::from_row)? else {
            return Err(Error::validation("Recurring session not found."));
        };
        let today = day::today();
        if !active {
            let end = iso_or_nil(end_date)?.unwrap_or_else(|| today.clone());
            self.run("UPDATE slot SET active=0, end_date=? WHERE id=?", &[&end, &id])?;
            return Ok(());
        }
        if self.slot_case_closed(&sl)? {
            return Err(Error::validation("This case is closed. Reopen it to resume its recurring sessions."));
        }
        self.tx(|| {
            if let Some(end) = &sl.end_date {
                let first = day::add(end, 1);
                let mut d = day::add(&first, (sl.weekday - day::weekday(&first) + 7) % 7);
                while d < today {
                    self.run("INSERT OR IGNORE INTO slot_skip(slot_id,date) VALUES(?,?)", &[&id, &d])?;
                    d = day::add(&d, 7);
                }
            }
            self.run("UPDATE slot SET active=1, end_date=NULL WHERE id=?", &[&id])?;
            Ok(())
        })
    }

    fn slot_case_closed(&self, sl: &Slot) -> Result<bool> {
        if let Some(c) = sl.client_id {
            return self.exists("SELECT 1 FROM client WHERE id=? AND closed_on IS NOT NULL", &[&c]);
        }
        if let Some(g) = sl.group_id {
            return self.exists("SELECT 1 FROM client_group WHERE id=? AND closed_on IS NOT NULL", &[&g]);
        }
        Ok(false)
    }

    pub fn delete_slot(&self, id: i64) -> Result<()> {
        self.run("DELETE FROM slot WHERE id=?", &[&id])?;
        Ok(())
    }

    pub fn slots(&self, active_only: bool) -> Result<Vec<Slot>> {
        let q = format!("SELECT sl.*, s.name AS site_name, c.code AS client_code, g.name AS group_name,
            sv.name AS supervisor_name FROM slot sl JOIN site s ON s.id=sl.site_id
            LEFT JOIN client c ON c.id=sl.client_id LEFT JOIN client_group g ON g.id=sl.group_id
            LEFT JOIN supervisor sv ON sv.id=sl.supervisor_id{} ORDER BY sl.weekday, sl.time",
            if active_only { " WHERE sl.active=1" } else { "" });
        self.query(&q, &[], Slot::from_row)
    }

    /// Occurrences in [start, end] not yet logged or skipped. A paused or ended slot still lists its
    /// occurrences up to its end date, so closing a case doesn't hide sessions you haven't confirmed.
    pub fn pending_slot_occurrences(&self, start: &str, end: &str) -> Result<Vec<SlotOccurrence>> {
        let mut out = vec![];
        let mut used = HashSet::new();          // each hand-logged session covers one occurrence at most
        for sl in self.slots(false)? {
            if !sl.active && sl.end_date.is_none() { continue; }   // paused before end dates were recorded
            let s_start = std::cmp::max(start, sl.start_date.as_str()).to_string();
            let s_end = match &sl.end_date { Some(e) => std::cmp::min(end, e.as_str()).to_string(), None => end.to_string() };
            let mut d = day::add(&s_start, (sl.weekday - day::weekday(&s_start) + 7) % 7);
            while d <= s_end {
                let logged = self.exists("SELECT 1 FROM entry WHERE slot_id=? AND date=?", &[&sl.id, &d])?
                    || self.logged_by_hand(&sl, &d, &mut used)?;
                let skipped = self.exists("SELECT 1 FROM slot_skip WHERE slot_id=? AND date=?", &[&sl.id, &d])?;
                if !logged && !skipped {
                    out.push(SlotOccurrence { id: format!("{}@{}", sl.id, d), slot: sl.clone(), date: d.clone() });
                }
                d = day::add(&d, 7);
            }
        }
        out.sort_by(|a, b| (&a.date, a.slot.time.as_deref().unwrap_or("")).cmp(&(&b.date, b.slot.time.as_deref().unwrap_or(""))));
        Ok(out)
    }

    /// A session logged by hand (not through another recurring slot) on the slot's date for the same
    /// client / group / supervisor and type covers that occurrence, so it isn't counted twice. Supervision
    /// must also match the activity (individual vs. group supervision with one supervisor are separate),
    /// and each hand-logged session covers only one occurrence.
    fn logged_by_hand(&self, sl: &Slot, date: &str, used: &mut HashSet<i64>) -> Result<bool> {
        let mut q = "SELECT id FROM entry WHERE date=? AND category=? AND slot_id IS NULL
            AND client_id IS ? AND group_id IS ? AND supervisor_id IS ?".to_string();
        let cat = sl.category.raw();
        let mut args: Vec<&dyn ToSql> = vec![&date, &cat, &sl.client_id, &sl.group_id, &sl.supervisor_id];
        if sl.supervisor_id.is_some() || (sl.client_id.is_none() && sl.group_id.is_none()) {
            q += " AND activity=?";
            args.push(&sl.activity);
        }
        q += " ORDER BY (activity=?) DESC, id";
        args.push(&sl.activity);
        let ids = self.query(&q, &args, |r| col_int(r, "id"))?;
        match ids.into_iter().flatten().find(|i| !used.contains(i)) {
            Some(i) => { used.insert(i); Ok(true) }
            None => Ok(false),
        }
    }

    pub fn confirm_slot(&self, id: i64, date: &str, minutes: Option<i64>) -> Result<i64> {
        let Some(sl) = self.one("SELECT * FROM slot WHERE id=?", &[&id], Slot::from_row)? else {
            return Err(Error::validation("Recurring session not found."));
        };
        let mut input = EntryInput::new(date, Some(sl.site_id), sl.category, &sl.activity, minutes.unwrap_or(sl.minutes));
        input.modality = sl.modality.clone();
        input.client_id = sl.client_id;
        input.group_id = sl.group_id;
        input.supervisor_id = sl.supervisor_id;
        input.specify = if vocab::needs_specify(&sl.activity) { Some("recurring".into()) } else { None };
        input.slot_id = Some(id);
        self.add_entry(&input)
    }

    pub fn skip_slot(&self, id: i64, date: &str) -> Result<()> {
        self.run("INSERT OR IGNORE INTO slot_skip(slot_id,date) VALUES(?,?)", &[&id, &date])?;
        Ok(())
    }

    pub fn backup(&self, dir: &std::path::Path) -> Result<std::path::PathBuf> {
        schema::backup(&self.conn, dir, 30, &day::today())
    }
}

/// Filters for `Repo::entries`.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryFilter {
    pub client_id: Option<i64>,
    pub group_id: Option<i64>,
    pub supervisor_id: Option<i64>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub limit: Option<i64>,
}

impl EntryFilter {
    pub fn all() -> Self { EntryFilter::default() }
    pub fn until(d: &str) -> Self { EntryFilter { until: Some(d.into()), ..Default::default() } }
    pub fn range(from: &str, to: &str) -> Self { EntryFilter { since: Some(from.into()), until: Some(to.into()), ..Default::default() } }
    pub fn client(id: i64) -> Self { EntryFilter { client_id: Some(id), ..Default::default() } }
    pub fn group(id: i64) -> Self { EntryFilter { group_id: Some(id), ..Default::default() } }
    pub fn supervisor(id: i64) -> Self { EntryFilter { supervisor_id: Some(id), ..Default::default() } }
}

fn col_int_idx(r: &Row) -> Option<i64> {
    match r.get_ref(0).ok()? {
        rusqlite::types::ValueRef::Integer(i) => Some(i),
        rusqlite::types::ValueRef::Real(f) => Some(f as i64),
        _ => None,
    }
}

#[allow(unused)]
fn _assert_params() { let _ = params![1]; }
