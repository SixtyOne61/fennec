//! The SQLite cache (ADR-0006): schema, opening, and the few writes the
//! indexer needs. It is only a cache: a database that cannot be opened or
//! has another schema version is deleted and created again.

use crate::symbols::{FileSymbols, SymbolKind};
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

/// Bump when the tables change: older databases are rebuilt.
pub(crate) const SCHEMA_VERSION: i64 = 3;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    basename TEXT NOT NULL,
    mtime INTEGER NOT NULL,
    size INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS files_basename ON files(basename);
CREATE TABLE IF NOT EXISTS symbols (
    id INTEGER PRIMARY KEY,
    file_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    qualified_name TEXT NOT NULL,
    kind TEXT NOT NULL,
    container TEXT NOT NULL,
    line INTEGER NOT NULL,
    col INTEGER NOT NULL,
    is_definition INTEGER NOT NULL,
    end_line INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS symbols_name ON symbols(name);
CREATE INDEX IF NOT EXISTS symbols_file ON symbols(file_id);
CREATE TABLE IF NOT EXISTS includes (
    file_id INTEGER NOT NULL,
    path TEXT NOT NULL,
    basename TEXT NOT NULL,
    line INTEGER NOT NULL,
    system INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS includes_file ON includes(file_id);
CREATE INDEX IF NOT EXISTS includes_basename ON includes(basename);
";

/// One parsed file, ready to be written.
pub(crate) struct FileRecord {
    /// Relative to the project root, `/` separated.
    pub path: String,
    /// Milliseconds since the Unix epoch.
    pub mtime: i64,
    pub size: i64,
    pub parsed: FileSymbols,
}

fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    // Readers (lookups) and the writer (indexer) run at the same time.
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(())
}

fn open_checked(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    configure(&conn)?;
    let version: Option<i64> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|v| v.parse().ok());
    match version {
        Some(SCHEMA_VERSION) => Ok(conn),
        Some(_) => Err(rusqlite::Error::InvalidQuery),
        None => {
            // New (or empty) database.
            let tables: i64 = conn.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )?;
            if tables > 0 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            conn.execute_batch(SCHEMA)?;
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
                [SCHEMA_VERSION.to_string()],
            )?;
            Ok(conn)
        }
    }
}

fn remove_database(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        let _ = std::fs::remove_file(p);
    }
}

/// Opens the database at `path`, creating it. One that is unreadable or has
/// another schema version is deleted and created again.
pub(crate) fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match open_checked(path) {
        Ok(conn) => Ok(conn),
        Err(e) => {
            log::warn!("{}: index database rebuilt ({e})", path.display());
            remove_database(path);
            open_checked(path)
        }
    }
}

/// Another connection to the same database, for lookups.
pub(crate) fn open_reader(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    Ok(conn)
}

/// `path -> (mtime, size)` of every indexed file.
pub(crate) fn known_files(conn: &Connection) -> rusqlite::Result<HashMap<String, (i64, i64)>> {
    let mut stmt = conn.prepare("SELECT path, mtime, size FROM files")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
    rows.collect()
}

/// Removes `removed` and replaces the rows of `records`, in one transaction.
pub(crate) fn apply(
    conn: &mut Connection,
    removed: &[String],
    records: &[FileRecord],
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    {
        let mut find = tx.prepare_cached("SELECT id FROM files WHERE path = ?1")?;
        let mut del_symbols = tx.prepare_cached("DELETE FROM symbols WHERE file_id = ?1")?;
        let mut del_includes = tx.prepare_cached("DELETE FROM includes WHERE file_id = ?1")?;
        let mut del_file = tx.prepare_cached("DELETE FROM files WHERE id = ?1")?;
        for path in removed {
            let id: Option<i64> = find.query_row([path], |r| r.get(0)).ok();
            if let Some(id) = id {
                del_symbols.execute([id])?;
                del_includes.execute([id])?;
                del_file.execute([id])?;
            }
        }

        let mut upsert = tx.prepare_cached(
            "INSERT INTO files (path, basename, mtime, size) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET mtime = excluded.mtime, size = excluded.size
             RETURNING id",
        )?;
        let mut add_symbol = tx.prepare_cached(
            "INSERT INTO symbols
                 (file_id, name, qualified_name, kind, container, line, col, is_definition, end_line)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        let mut add_include = tx.prepare_cached(
            "INSERT INTO includes (file_id, path, basename, line, system) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for r in records {
            let basename = r.path.rsplit('/').next().unwrap_or(&r.path).to_lowercase();
            let id: i64 =
                upsert.query_row(params![r.path, basename, r.mtime, r.size], |row| row.get(0))?;
            del_symbols.execute([id])?;
            del_includes.execute([id])?;
            for s in &r.parsed.symbols {
                add_symbol.execute(params![
                    id,
                    s.name,
                    s.qualified_name,
                    s.kind.as_str(),
                    s.container,
                    s.line,
                    s.column,
                    s.is_definition,
                    s.end_line
                ])?;
            }
            for i in &r.parsed.includes {
                let basename = i
                    .path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&i.path)
                    .to_lowercase();
                add_include.execute(params![id, i.path, basename, i.line, i.system])?;
            }
        }
    }
    tx.commit()
}

/// Empties every table ("Rebuild index").
pub(crate) fn clear(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "DELETE FROM symbols; DELETE FROM includes; DELETE FROM files;
         DELETE FROM meta WHERE key = 'complete';",
    )?;
    tx.commit()?;
    // Give the space back; failing to is harmless.
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;");
    Ok(())
}

/// A value of the `meta` table.
pub(crate) fn meta_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
        .ok()
}

pub(crate) fn meta_set(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [key, value],
    )?;
    Ok(())
}

/// `(files, symbols)` indexed so far.
pub(crate) fn counts(conn: &Connection) -> rusqlite::Result<(usize, usize)> {
    let files: i64 = conn.query_row("SELECT count(*) FROM files", [], |r| r.get(0))?;
    let symbols: i64 = conn.query_row("SELECT count(*) FROM symbols", [], |r| r.get(0))?;
    Ok((files as usize, symbols as usize))
}

pub(crate) fn kind_of(s: &str) -> SymbolKind {
    SymbolKind::parse(s).unwrap_or(SymbolKind::Function)
}
