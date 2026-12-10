//! Clinical Hours Tracker core: the database, AAPI rollup, goals, semesters, weekly recap, batch import
//! and Excel export. No UI. Database-compatible with the Mac (Swift) app.

pub mod error;
pub mod day;
pub mod vocab;
pub mod model;
pub mod schema;
pub mod repo;
pub mod aapi;
pub mod goals;
pub mod semester;
pub mod recap;
pub mod batch;
pub mod zip;
pub mod xlsx;
pub mod export;
pub mod config;

pub use error::{Error, Result};
pub use repo::{EntryFilter, Repo};
