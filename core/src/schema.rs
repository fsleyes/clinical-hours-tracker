//! The database schema (PRAGMA user_version = number of migrations applied).
//! Identical to the Mac app's, so either app can open the other's database.

use crate::day;
use crate::error::{Error, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub const V1: &str = r#"
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT
);

CREATE TABLE site (
    id             INTEGER PRIMARY KEY,
    name           TEXT NOT NULL UNIQUE COLLATE NOCASE,
    setting_type   TEXT NOT NULL,
    degree_program TEXT NOT NULL CHECK (degree_program IN ('Doctoral','Terminal Masters')),
    start_date     TEXT,
    end_date       TEXT,
    notes          TEXT,
    active         INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE supervisor (
    id              INTEGER PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE COLLATE NOCASE,
    supervisor_type TEXT NOT NULL,
    site_id         INTEGER REFERENCES site(id) ON DELETE SET NULL,
    active          INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE client (
    id          INTEGER PRIMARY KEY,
    code        TEXT NOT NULL UNIQUE COLLATE NOCASE,
    site_id     INTEGER NOT NULL REFERENCES site(id),
    age_group   TEXT NOT NULL,
    race        TEXT,
    gender      TEXT,
    orientation TEXT,
    notes       TEXT,
    opened_on   TEXT,                       -- case opened (optional)
    closed_on   TEXT,                       -- case closed; NULL = open
    closure_note TEXT,
    created_at  TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE client_disability (
    client_id  INTEGER NOT NULL REFERENCES client(id) ON DELETE CASCADE,
    disability TEXT NOT NULL,
    PRIMARY KEY (client_id, disability)
);

CREATE TABLE client_group (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
    group_type TEXT NOT NULL CHECK (group_type IN ('Group Therapy','Family Therapy','Couples Therapy')),
    site_id    INTEGER NOT NULL REFERENCES site(id),
    age_group  TEXT,
    notes      TEXT,
    closed_on  TEXT,                        -- group ended; NULL = ongoing
    closure_note TEXT
);

CREATE TABLE instrument (
    id     INTEGER PRIMARY KEY,
    name   TEXT NOT NULL UNIQUE COLLATE NOCASE,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE slot (
    id         INTEGER PRIMARY KEY,
    weekday    INTEGER NOT NULL CHECK (weekday BETWEEN 0 AND 6),  -- Monday = 0
    time       TEXT,
    site_id    INTEGER NOT NULL REFERENCES site(id),
    category   TEXT NOT NULL DEFAULT 'intervention'
               CHECK (category IN ('intervention','assessment','supervision','support')),
    activity   TEXT NOT NULL,
    minutes    INTEGER NOT NULL CHECK (minutes > 0),
    modality   TEXT NOT NULL DEFAULT 'In person',
    client_id     INTEGER REFERENCES client(id) ON DELETE CASCADE,
    group_id      INTEGER REFERENCES client_group(id) ON DELETE CASCADE,
    supervisor_id INTEGER REFERENCES supervisor(id) ON DELETE CASCADE,
    start_date TEXT NOT NULL,
    end_date   TEXT,
    active     INTEGER NOT NULL DEFAULT 1,
    CHECK (NOT (client_id IS NOT NULL AND group_id IS NOT NULL))
);

CREATE TABLE slot_skip (
    slot_id INTEGER NOT NULL REFERENCES slot(id) ON DELETE CASCADE,
    date    TEXT NOT NULL,
    PRIMARY KEY (slot_id, date)
);

CREATE TABLE entry (
    id            INTEGER PRIMARY KEY,
    date          TEXT NOT NULL,                 -- YYYY-MM-DD
    site_id       INTEGER NOT NULL REFERENCES site(id),
    category      TEXT NOT NULL CHECK (category IN ('intervention','assessment','supervision','support')),
    activity      TEXT NOT NULL,
    minutes       INTEGER NOT NULL CHECK (minutes > 0),
    modality      TEXT NOT NULL DEFAULT 'In person',
    client_id     INTEGER REFERENCES client(id),
    group_id      INTEGER REFERENCES client_group(id),
    supervisor_id INTEGER REFERENCES supervisor(id),
    purpose       TEXT,                          -- assessment: Clinical / Research
    specify       TEXT,                          -- for "(specify)" categories
    note          TEXT,
    slot_id       INTEGER REFERENCES slot(id) ON DELETE SET NULL,
    created_at    TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at    TEXT NOT NULL DEFAULT (datetime('now')),
    CHECK (NOT (client_id IS NOT NULL AND group_id IS NOT NULL)),
    CHECK (category = 'supervision' OR supervisor_id IS NULL)
);
CREATE INDEX entry_date   ON entry(date);
CREATE INDEX entry_client ON entry(client_id);
CREATE INDEX entry_group  ON entry(group_id);
CREATE UNIQUE INDEX entry_slot_date ON entry(slot_id, date) WHERE slot_id IS NOT NULL;

CREATE TABLE entry_instrument (
    entry_id      INTEGER NOT NULL REFERENCES entry(id) ON DELETE CASCADE,
    instrument_id INTEGER NOT NULL REFERENCES instrument(id),
    PRIMARY KEY (entry_id, instrument_id)
);

CREATE TABLE report (
    id          INTEGER PRIMARY KEY,
    client_id   INTEGER NOT NULL REFERENCES client(id),
    date        TEXT NOT NULL,
    report_type TEXT NOT NULL CHECK (report_type IN ('Standard Report','Integrated Report')),
    purpose     TEXT NOT NULL DEFAULT 'Clinical',
    note        TEXT
);

CREATE TABLE report_instrument (
    report_id     INTEGER NOT NULL REFERENCES report(id) ON DELETE CASCADE,
    instrument_id INTEGER NOT NULL REFERENCES instrument(id),
    PRIMARY KEY (report_id, instrument_id)
);

-- Entry with everything derived (degree, setting type, age, supervisor type).
CREATE VIEW entry_full AS
SELECT e.*,
       s.name           AS site_name,
       s.setting_type   AS setting_type,
       s.degree_program AS degree,
       c.code           AS client_code,
       g.name           AS group_name,
       g.group_type     AS group_type,
       COALESCE(c.age_group, g.age_group) AS age_group,
       sv.name          AS supervisor_name,
       sv.supervisor_type AS supervisor_type
FROM entry e
JOIN site s            ON s.id = e.site_id
LEFT JOIN client c     ON c.id = e.client_id
LEFT JOIN client_group g ON g.id = e.group_id
LEFT JOIN supervisor sv  ON sv.id = e.supervisor_id;
"#;

pub const V2: &str = r#"
ALTER TABLE entry ADD COLUMN batch_id TEXT;
CREATE INDEX entry_batch ON entry(batch_id) WHERE batch_id IS NOT NULL;
UPDATE entry SET batch_id = 'legacy-' || created_at || '-' || COALESCE(client_id, '') || '-'
                           || COALESCE(group_id, '') || '-' || activity
WHERE slot_id IS NULL
  AND (created_at, COALESCE(client_id, -1), COALESCE(group_id, -1), activity) IN (
      SELECT created_at, COALESCE(client_id, -1), COALESCE(group_id, -1), activity
      FROM entry WHERE slot_id IS NULL
      GROUP BY created_at, COALESCE(client_id, -1), COALESCE(group_id, -1), activity
      HAVING COUNT(*) > 1);
DROP VIEW entry_full;
CREATE VIEW entry_full AS
SELECT e.*,
       s.name           AS site_name,
       s.setting_type   AS setting_type,
       s.degree_program AS degree,
       c.code           AS client_code,
       g.name           AS group_name,
       g.group_type     AS group_type,
       COALESCE(c.age_group, g.age_group) AS age_group,
       sv.name          AS supervisor_name,
       sv.supervisor_type AS supervisor_type
FROM entry e
JOIN site s            ON s.id = e.site_id
LEFT JOIN client c     ON c.id = e.client_id
LEFT JOIN client_group g ON g.id = e.group_id
LEFT JOIN supervisor sv  ON sv.id = e.supervisor_id;
"#;

pub const V3: &str = r#"
ALTER TABLE entry ADD COLUMN planned INTEGER NOT NULL DEFAULT 0;
UPDATE entry SET planned = 1 WHERE date > date(created_at, 'localtime');
"#;

pub const V4: &str = r#"
ALTER TABLE client ADD COLUMN kind TEXT NOT NULL DEFAULT 'therapy' CHECK (kind IN ('therapy','assessment'));
UPDATE client SET kind = 'assessment'
WHERE NOT EXISTS (SELECT 1 FROM entry e WHERE e.client_id = client.id AND e.category = 'intervention')
  AND EXISTS (SELECT 1 FROM entry e WHERE e.client_id = client.id AND e.category = 'assessment');
"#;

pub const V5: &str = r#"
CREATE TABLE semester (
    id            INTEGER PRIMARY KEY,
    name          TEXT NOT NULL,
    start_date    TEXT NOT NULL UNIQUE,
    supervisor_id INTEGER REFERENCES supervisor(id) ON DELETE SET NULL
);
"#;

/// v6: the individual members of a group, family or couple (initials, demographics, notes).
/// They aren't clients: they never appear in client lists or pickers and add no hours.
/// AAPI demographics count each one.
pub const V6: &str = r#"
CREATE TABLE group_member (
    id          INTEGER PRIMARY KEY,
    group_id    INTEGER NOT NULL REFERENCES client_group(id) ON DELETE CASCADE,
    initials    TEXT NOT NULL COLLATE NOCASE,
    age_group   TEXT,
    race        TEXT,
    gender      TEXT,
    orientation TEXT,
    notes       TEXT,
    UNIQUE (group_id, initials)
);

CREATE TABLE group_member_disability (
    member_id  INTEGER NOT NULL REFERENCES group_member(id) ON DELETE CASCADE,
    disability TEXT NOT NULL,
    PRIMARY KEY (member_id, disability)
);
"#;

pub const MIGRATIONS: [&str; 6] = [V1, V2, V3, V4, V5, V6];

pub fn user_version(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Open (creating if needed) and bring the schema up to date.
pub fn open(path: &str) -> Result<Connection> {
    let conn = if path == ":memory:" { Connection::open_in_memory()? } else { Connection::open(path)? };
    conn.busy_timeout(std::time::Duration::from_millis(3000))?;
    conn.execute_batch("PRAGMA foreign_keys = ON")?;
    if path != ":memory:" {
        let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    }
    migrate(&conn)?;
    Ok(conn)
}

pub fn migrate(conn: &Connection) -> Result<()> {
    let version = user_version(conn)? as usize;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
        conn.execute_batch("SAVEPOINT migrate")?;
        let step = conn.execute_batch(sql).and_then(|_| conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1)));
        match step {
            Ok(()) => conn.execute_batch("RELEASE migrate")?,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK TO migrate; RELEASE migrate");
                return Err(Error::Db(e));
            }
        }
    }
    Ok(())
}

/// Online copy of the whole database to another file.
pub fn backup_to(conn: &Connection, dest: &Path) -> Result<()> {
    let mut out = Connection::open(dest)?;
    let b = rusqlite::backup::Backup::new(conn, &mut out)?;
    b.run_to_completion(256, std::time::Duration::from_millis(0), None)?;
    Ok(())
}

/// Before a schema upgrade, keep an untouched copy of the database in `backup_dir`
/// (tracker-before-v<N>-<date>.db). Returns the copy's path if one was made.
pub fn backup_before_upgrade(db_path: &Path, backup_dir: &Path) -> Result<Option<PathBuf>> {
    if !db_path.exists() { return Ok(None); }
    let conn = Connection::open(db_path)?;
    let version = user_version(&conn)? as usize;
    if version == 0 || version >= MIGRATIONS.len() { return Ok(None); }
    std::fs::create_dir_all(backup_dir)?;
    let target = backup_dir.join(format!("tracker-before-v{}-{}.db", MIGRATIONS.len(), day::today()));
    if !target.exists() { backup_to(&conn, &target)?; }
    Ok(Some(target))
}

/// One snapshot per day (tracker-YYYY-MM-DD.db); keep the newest `keep`.
pub fn backup(conn: &Connection, dir: &Path, keep: usize, today: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join(format!("tracker-{today}.db"));
    let _ = std::fs::remove_file(&target);
    backup_to(conn, &target)?;
    let mut snaps: Vec<String> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.starts_with("tracker-") && n.ends_with(".db"))
        .collect();
    snaps.sort();
    if snaps.len() > keep {
        for old in &snaps[..snaps.len() - keep] { let _ = std::fs::remove_file(dir.join(old)); }
    }
    Ok(target)
}
