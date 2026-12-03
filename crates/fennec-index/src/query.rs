//! Lookups over the database. They use their own read connection, so they
//! work while the indexer is writing (they see the files written so far).

use crate::indexer::{Index, lock};
use crate::store::kind_of;
use crate::symbols::{Include, Symbol};
use rusqlite::{Row, params};

/// A symbol and the file (relative to the project root) it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolHit {
    pub file: String,
    pub symbol: Symbol,
    /// From the engine's headers rather than the project.
    pub engine: bool,
}

/// A line of a file that includes another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludeRef {
    /// The including file, relative to the project root.
    pub file: String,
    /// 1-based line of the `#include`.
    pub line: u32,
    /// The include as written.
    pub include: String,
}

/// Columns every symbol query selects, after the file path.
const SYMBOL_COLUMNS: &str = "f.path, s.name, s.qualified_name, s.kind, s.container, s.line, s.col, s.is_definition, s.end_line";

fn hit(r: &Row) -> rusqlite::Result<SymbolHit> {
    Ok(SymbolHit {
        engine: false,
        file: r.get(0)?,
        symbol: Symbol {
            name: r.get(1)?,
            qualified_name: r.get(2)?,
            kind: kind_of(&r.get::<_, String>(3)?),
            container: r.get(4)?,
            line: r.get(5)?,
            column: r.get(6)?,
            is_definition: r.get(7)?,
            end_line: r.get(8)?,
        },
    })
}

impl Index {
    /// Every symbol called exactly `name`, in any file: the project's, then
    /// the engine's when its headers are attached.
    pub fn symbols_named(&self, name: &str) -> Vec<SymbolHit> {
        let mut hits = self.local_symbols_named(name);
        if let Some(engine) = self.engine() {
            hits.extend(engine.local_symbols_named(name).into_iter().map(|mut h| {
                h.engine = true;
                h
            }));
        }
        hits
    }

    fn local_symbols_named(&self, name: &str) -> Vec<SymbolHit> {
        let conn = lock(&self.inner.reader);
        let sql = format!(
            "SELECT {SYMBOL_COLUMNS} FROM symbols s JOIN files f ON f.id = s.file_id
             WHERE s.name = ?1 ORDER BY f.path, s.line"
        );
        collect(&conn, &sql, params![name])
    }

    /// The symbols of one file (`rel`: relative path), in file order.
    pub fn symbols_in_file(&self, rel: &str) -> Vec<Symbol> {
        let conn = lock(&self.inner.reader);
        let sql = format!(
            "SELECT {SYMBOL_COLUMNS} FROM symbols s JOIN files f ON f.id = s.file_id
             WHERE f.path = ?1 ORDER BY s.line, s.col, s.id"
        );
        collect(&conn, &sql, params![rel])
            .into_iter()
            .map(|h| h.symbol)
            .collect()
    }

    /// The `#include` lines of one file of the project, in file order.
    pub fn includes_of_file(&self, rel: &str) -> Vec<Include> {
        let conn = lock(&self.inner.reader);
        let run = || -> rusqlite::Result<Vec<Include>> {
            let mut stmt = conn.prepare_cached(
                "SELECT i.path, i.line, i.system FROM includes i JOIN files f ON f.id = i.file_id
                 WHERE f.path = ?1 ORDER BY i.line",
            )?;
            let rows = stmt.query_map([rel], |r| {
                Ok(Include {
                    path: r.get(0)?,
                    line: r.get(1)?,
                    system: r.get(2)?,
                })
            })?;
            rows.collect()
        };
        run().unwrap_or_else(|e| {
            log::warn!("index query failed: {e}");
            Vec::new()
        })
    }
}

fn collect(conn: &rusqlite::Connection, sql: &str, p: impl rusqlite::Params) -> Vec<SymbolHit> {
    let run = || -> rusqlite::Result<Vec<SymbolHit>> {
        let mut stmt = conn.prepare_cached(sql)?;
        let rows = stmt.query_map(p, hit)?;
        rows.collect()
    };
    run().unwrap_or_else(|e| {
        log::warn!("index query failed: {e}");
        Vec::new()
    })
}
