//! The vectors of a project ([ADR-0009](../../../docs/adr/0009-int8-vectors-in-sqlite.md)):
//! a SQLite file per project in `ai\vectors\`, a cache safe to delete.
//!
//! Each chunk has a row (file, lines, name, kind, text hash) and a slot in a
//! block: blocks hold [`BLOCK`] vectors of int8 values plus one scale per
//! vector, one block per row, so a search reads few large rows. A search
//! scans every block from disk (no vector kept in memory) and keeps the
//! best [`TOP_K`]. Each file whose chunks are all stored also has a stamp
//! (modification date and size), so a pass skips unchanged files unread.

use crate::chunks::Chunk;
use crate::layout::AiDir;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Vectors per block (one row of the `blocks` table).
pub const BLOCK: usize = 1024;
/// Results of a search.
pub const TOP_K: usize = 50;
/// Dimensions of the pinned embedding model (embeddinggemma-2, all kept).
pub const EMBEDDING_DIMS: usize = 768;
/// Bumped when the layout below changes. Version 1 (no `stamps` table) is
/// migrated in place; any other version is rebuilt.
const SCHEMA_VERSION: &str = "2";
/// Scale of a free slot (a deleted chunk): skipped by the scan.
const FREE: f32 = -1.0;

const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE chunks (
    id INTEGER PRIMARY KEY,
    file TEXT NOT NULL,
    start_line INTEGER NOT NULL,
    end_line INTEGER NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    hash INTEGER NOT NULL,
    block INTEGER NOT NULL,
    slot INTEGER NOT NULL,
    UNIQUE (block, slot)
);
CREATE INDEX chunks_file ON chunks(file);
CREATE TABLE blocks (id INTEGER PRIMARY KEY, scales BLOB NOT NULL, data BLOB NOT NULL);
CREATE TABLE free (block INTEGER NOT NULL, slot INTEGER NOT NULL, PRIMARY KEY (block, slot));
";

/// Added by schema version 2: the date and size of each file whose chunks
/// are all stored, so a pass skips unchanged files without reading them.
const STAMPS: &str = "
CREATE TABLE IF NOT EXISTS stamps (
    file TEXT PRIMARY KEY,
    modified INTEGER NOT NULL,
    size INTEGER NOT NULL
) WITHOUT ROWID;
";

/// A file's modification date (nanoseconds since 1970) and size, as the
/// file system reports them without opening the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: i64,
    pub size: u64,
}

impl FileStamp {
    /// `None` when the date is not available.
    pub fn of(meta: &std::fs::Metadata) -> Option<Self> {
        let modified = meta.modified().ok()?;
        let ns = match modified.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => i64::try_from(d.as_nanos()).ok()?,
            Err(e) => -i64::try_from(e.duration().as_nanos()).ok()?,
        };
        Some(Self {
            modified: ns,
            size: meta.len(),
        })
    }
}

/// Where the vectors of the project at `root` live.
pub fn vectors_path(dir: &AiDir, root: &Path) -> PathBuf {
    dir.vectors()
        .join(format!("{}.db", fennec_index::path_hash(root)))
}

/// A chunk as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChunk {
    pub id: i64,
    pub file: String,
    pub start_line: u32,
    pub end_line: u32,
    pub name: String,
    pub kind: String,
    pub hash: i64,
}

/// A search result, best first.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub chunk: StoredChunk,
    /// Dot product of the normalized vectors, about -1 to 1.
    pub score: f32,
}

/// int8 values and the scale that brings them back: `value * scale`.
pub fn quantize(v: &[f32]) -> (Vec<i8>, f32) {
    let max = v.iter().fold(0f32, |m, x| m.max(x.abs()));
    if max == 0.0 || !max.is_finite() {
        return (vec![0; v.len()], 0.0);
    }
    let scale = max / 127.0;
    let q = v
        .iter()
        .map(|x| (x / scale).round().clamp(-127.0, 127.0) as i8)
        .collect();
    (q, scale)
}

/// Dot product of a stored vector (int8 values as stored bytes) and `q`.
fn dot(stored: &[u8], q: &[i8]) -> i32 {
    stored
        .iter()
        .zip(q)
        .map(|(&x, &y)| i32::from(x as i8) * i32::from(y))
        .sum()
}

pub struct VectorStore {
    conn: Connection,
    path: PathBuf,
    dims: usize,
}

impl VectorStore {
    /// Opens the store at `path`, creating it. A store of another schema,
    /// model or dimension count, or one that cannot be read, is deleted and
    /// created again (every chunk is embedded again).
    pub fn open(path: &Path, model: &str, dims: usize) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = match open_checked(path, model, dims) {
            Ok(conn) => conn,
            Err(_) => {
                delete_files(path);
                open_checked(path, model, dims)?
            }
        };
        Ok(Self {
            conn,
            path: path.to_path_buf(),
            dims,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Number of chunks stored.
    pub fn len(&self) -> rusqlite::Result<usize> {
        self.conn
            .query_row("SELECT count(*) FROM chunks", [], |r| r.get::<_, i64>(0))
            .map(|n| n as usize)
    }

    pub fn is_empty(&self) -> rusqlite::Result<bool> {
        self.len().map(|n| n == 0)
    }

    /// Files with at least one chunk.
    pub fn files(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT file FROM chunks ORDER BY file")?;
        stmt.query_map([], |r| r.get(0))?.collect()
    }

    /// The chunks of `file`, in line order.
    pub fn chunks_of_file(&self, file: &str) -> rusqlite::Result<Vec<StoredChunk>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, file, start_line, end_line, name, kind, hash FROM chunks
             WHERE file = ?1 ORDER BY start_line, id",
        )?;
        stmt.query_map([file], stored)?.collect()
    }

    /// Adds chunks with their vectors (each of `dims` values), filling free
    /// slots first. Each block touched is read and written once per call:
    /// callers should pass many chunks at a time.
    pub fn insert(&mut self, items: &[(Chunk, Vec<f32>)]) -> rusqlite::Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let dims = self.dims;
        if let Some((c, v)) = items.iter().find(|(_, v)| v.len() != dims) {
            return Err(rusqlite::Error::ToSqlConversionFailure(
                format!("{}: vector of {} values, expected {dims}", c.name, v.len()).into(),
            ));
        }
        let tx = self.conn.transaction()?;
        let slots = allocate(&tx, items.len())?;
        let mut by_block: BTreeMap<i64, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, &(block, slot)) in slots.iter().enumerate() {
            by_block.entry(block).or_default().push((slot, i));
        }
        for (block, entries) in by_block {
            let (mut scales, mut data) = read_block(&tx, block, dims)?;
            for (slot, i) in entries {
                let (q, scale) = quantize(&items[i].1);
                scales[slot] = scale;
                data[slot * dims..(slot + 1) * dims].copy_from_slice(&q);
            }
            write_block(&tx, block, &scales, &data)?;
        }
        {
            let mut add = tx.prepare_cached(
                "INSERT INTO chunks (file, start_line, end_line, name, kind, hash, block, slot)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for ((chunk, _), &(block, slot)) in items.iter().zip(&slots) {
                add.execute(params![
                    chunk.file,
                    chunk.start_line,
                    chunk.end_line,
                    chunk.name,
                    chunk.kind,
                    chunk.hash(),
                    block,
                    slot as i64
                ])?;
            }
        }
        tx.commit()
    }

    /// Deletes chunks by id; their slots are reused by later inserts.
    pub fn remove(&mut self, ids: &[i64]) -> rusqlite::Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        let mut by_block: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        {
            let mut find = tx.prepare_cached("SELECT block, slot FROM chunks WHERE id = ?1")?;
            let mut del = tx.prepare_cached("DELETE FROM chunks WHERE id = ?1")?;
            let mut free =
                tx.prepare_cached("INSERT OR IGNORE INTO free (block, slot) VALUES (?1, ?2)")?;
            for &id in ids {
                let Some((block, slot)) = find
                    .query_row([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
                    .optional()?
                else {
                    continue;
                };
                del.execute([id])?;
                free.execute(params![block, slot])?;
                by_block.entry(block).or_default().push(slot as usize);
            }
        }
        for (block, slots) in by_block {
            let mut scales = read_scales(&tx, block)?;
            for slot in slots {
                scales[slot] = FREE;
            }
            tx.execute(
                "UPDATE blocks SET scales = ?2 WHERE id = ?1",
                params![block, f32_bytes(&scales)],
            )?;
        }
        tx.commit()
    }

    /// Deletes every chunk of `file` and its stamp (deleted file).
    pub fn remove_file(&mut self, file: &str) -> rusqlite::Result<()> {
        let ids: Vec<i64> = self.chunks_of_file(file)?.iter().map(|c| c.id).collect();
        self.remove(&ids)?;
        self.conn
            .prepare_cached("DELETE FROM stamps WHERE file = ?1")?
            .execute([file])
            .map(|_| ())
    }

    /// Files with chunks or a stamp.
    pub fn known_files(&self) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT file FROM chunks UNION SELECT file FROM stamps ORDER BY file")?;
        stmt.query_map([], |r| r.get(0))?.collect()
    }

    /// The date and size `file` had when its chunks were last all stored.
    pub fn stamp(&self, file: &str) -> rusqlite::Result<Option<FileStamp>> {
        self.conn
            .prepare_cached("SELECT modified, size FROM stamps WHERE file = ?1")?
            .query_row([file], |r| {
                Ok(FileStamp {
                    modified: r.get(0)?,
                    size: r.get::<_, i64>(1)? as u64,
                })
            })
            .optional()
    }

    /// Records the stamps of files whose chunks are all stored.
    pub fn set_stamps(&mut self, stamps: &[(String, FileStamp)]) -> rusqlite::Result<()> {
        if stamps.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut set = tx.prepare_cached(
                "INSERT OR REPLACE INTO stamps (file, modified, size) VALUES (?1, ?2, ?3)",
            )?;
            for (file, s) in stamps {
                set.execute(params![file, s.modified, s.size as i64])?;
            }
        }
        tx.commit()
    }

    /// Forgets every stamp unless they were recorded for `version` (of the
    /// chunking): the next pass then reads every file again, and embeds
    /// only the chunks whose text changed.
    pub fn keep_stamps_of(&mut self, version: &str) -> rusqlite::Result<()> {
        let found: Option<String> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'stamps'", [], |r| {
                r.get(0)
            })
            .optional()?;
        if found.as_deref() == Some(version) {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM stamps", [])?;
        tx.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('stamps', ?1)",
            [version],
        )?;
        tx.commit()
    }

    /// Moves chunks whose text did not change but whose lines did (code
    /// added above them): `(id, start_line, end_line)`.
    pub fn set_lines(&mut self, moves: &[(i64, u32, u32)]) -> rusqlite::Result<()> {
        if moves.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut set = tx
                .prepare_cached("UPDATE chunks SET start_line = ?2, end_line = ?3 WHERE id = ?1")?;
            for &(id, start, end) in moves {
                set.execute(params![id, start, end])?;
            }
        }
        tx.commit()
    }

    /// Deletes every chunk, vector and stamp, and the `prepared` mark; the
    /// file stays (another connection may have it open).
    pub fn clear(&mut self) -> rusqlite::Result<()> {
        self.conn.execute_batch(
            "BEGIN;
             DELETE FROM chunks; DELETE FROM blocks; DELETE FROM free; DELETE FROM stamps;
             DELETE FROM meta WHERE key = 'prepared';
             COMMIT;
             VACUUM;",
        )
    }

    /// Whether a first pass over the project completed (then updates run by
    /// themselves).
    pub fn is_prepared(&self) -> rusqlite::Result<bool> {
        self.conn
            .query_row("SELECT 1 FROM meta WHERE key = 'prepared'", [], |_| Ok(()))
            .optional()
            .map(|r| r.is_some())
    }

    pub fn set_prepared(&mut self) -> rusqlite::Result<()> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('prepared', '1')",
                [],
            )
            .map(|_| ())
    }

    /// The [`TOP_K`] chunks closest to `query` (a normalized vector),
    /// scanning every block from disk.
    pub fn search(&self, query: &[f32]) -> rusqlite::Result<Vec<Hit>> {
        let dims = self.dims;
        let (q, q_scale) = quantize(query);
        if query.len() != dims || q_scale == 0.0 {
            return Ok(Vec::new());
        }
        let mut best = TopK::new(TOP_K);
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, scales, data FROM blocks")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let block: i64 = row.get(0)?;
            let scales = row.get_ref(1)?.as_blob()?;
            let data = row.get_ref(2)?.as_blob()?;
            for (slot, vector) in data.chunks_exact(dims).enumerate() {
                let s = &scales[slot * 4..slot * 4 + 4];
                let scale = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                if scale <= 0.0 {
                    continue;
                }
                let score = dot(vector, &q) as f32 * scale * q_scale;
                best.push(score, block, slot);
            }
        }
        let mut find = self.conn.prepare_cached(
            "SELECT id, file, start_line, end_line, name, kind, hash FROM chunks
             WHERE block = ?1 AND slot = ?2",
        )?;
        let mut hits = Vec::new();
        for (score, block, slot) in best.into_sorted() {
            if let Some(chunk) = find
                .query_row(params![block, slot as i64], stored)
                .optional()?
            {
                hits.push(Hit { chunk, score });
            }
        }
        Ok(hits)
    }
}

fn stored(r: &rusqlite::Row) -> rusqlite::Result<StoredChunk> {
    Ok(StoredChunk {
        id: r.get(0)?,
        file: r.get(1)?,
        start_line: r.get(2)?,
        end_line: r.get(3)?,
        name: r.get(4)?,
        kind: r.get(5)?,
        hash: r.get(6)?,
    })
}

fn open_checked(path: &Path, model: &str, dims: usize) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    let tables: i64 = conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table'",
        [],
        |r| r.get(0),
    )?;
    let expected = [
        ("schema_version", SCHEMA_VERSION.to_string()),
        ("model", model.to_string()),
        ("dims", dims.to_string()),
    ];
    if tables == 0 {
        conn.execute_batch(SCHEMA)?;
        conn.execute_batch(STAMPS)?;
        for (k, v) in &expected {
            conn.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)",
                params![k, v],
            )?;
        }
        return Ok(conn);
    }
    let meta = |k: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get(0))
            .optional()
    };
    for (k, v) in &expected[1..] {
        if meta(k)?.as_deref() != Some(v.as_str()) {
            return Err(rusqlite::Error::InvalidQuery);
        }
    }
    match meta("schema_version")?.as_deref() {
        Some(SCHEMA_VERSION) => {}
        // Version 1 lacks the stamps: added, the vectors stay.
        Some("1") => conn.execute_batch(&format!(
            "BEGIN;
             {STAMPS}
             UPDATE meta SET value = '{SCHEMA_VERSION}' WHERE key = 'schema_version';
             COMMIT;"
        ))?,
        _ => return Err(rusqlite::Error::InvalidQuery),
    }
    Ok(conn)
}

/// Deletes the store files (the database and its WAL files).
pub fn delete_files(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        let _ = std::fs::remove_file(p);
    }
}

/// `n` slots for new chunks: free ones first, then after the last used.
fn allocate(tx: &rusqlite::Transaction, n: usize) -> rusqlite::Result<Vec<(i64, usize)>> {
    let mut slots: Vec<(i64, usize)> = {
        let mut stmt =
            tx.prepare_cached("SELECT block, slot FROM free ORDER BY block, slot LIMIT ?1")?;
        stmt.query_map([n as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? as usize))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    {
        let mut del = tx.prepare_cached("DELETE FROM free WHERE block = ?1 AND slot = ?2")?;
        for &(block, slot) in &slots {
            del.execute(params![block, slot as i64])?;
        }
    }
    if slots.len() < n {
        let last: Option<(i64, i64)> = tx
            .query_row(
                "SELECT block, max(slot) FROM (
                     SELECT block, slot FROM chunks UNION ALL SELECT block, slot FROM free
                 ) WHERE block = (SELECT max(id) FROM blocks)",
                [],
                |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?)),
            )
            .map(|(b, s)| b.zip(s))?;
        let (mut block, mut next) = match last {
            Some((b, s)) => (b, s as usize + 1),
            None => {
                let max: Option<i64> =
                    tx.query_row("SELECT max(id) FROM blocks", [], |r| r.get(0))?;
                (max.map_or(0, |m| m + 1), 0)
            }
        };
        while slots.len() < n {
            if next == BLOCK {
                block += 1;
                next = 0;
            }
            slots.push((block, next));
            next += 1;
        }
    }
    Ok(slots)
}

fn read_scales(tx: &rusqlite::Transaction, block: i64) -> rusqlite::Result<Vec<f32>> {
    let bytes: Option<Vec<u8>> = tx
        .query_row("SELECT scales FROM blocks WHERE id = ?1", [block], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(bytes.map_or_else(
        || vec![FREE; BLOCK],
        |b| {
            b.as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c))
                .collect()
        },
    ))
}

fn read_block(
    tx: &rusqlite::Transaction,
    block: i64,
    dims: usize,
) -> rusqlite::Result<(Vec<f32>, Vec<i8>)> {
    let scales = read_scales(tx, block)?;
    let data: Option<Vec<u8>> = tx
        .query_row("SELECT data FROM blocks WHERE id = ?1", [block], |r| {
            r.get(0)
        })
        .optional()?;
    let data = data.map_or_else(
        || vec![0i8; BLOCK * dims],
        |d| d.into_iter().map(|b| b as i8).collect(),
    );
    Ok((scales, data))
}

fn write_block(
    tx: &rusqlite::Transaction,
    block: i64,
    scales: &[f32],
    data: &[i8],
) -> rusqlite::Result<()> {
    let bytes: Vec<u8> = data.iter().map(|&b| b as u8).collect();
    tx.execute(
        "INSERT INTO blocks (id, scales, data) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET scales = excluded.scales, data = excluded.data",
        params![block, f32_bytes(scales), bytes],
    )?;
    Ok(())
}

fn f32_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// The `k` best scores seen, with where they are.
struct TopK {
    k: usize,
    items: Vec<(f32, i64, usize)>,
    /// Lowest score kept, once full.
    floor: f32,
}

impl TopK {
    fn new(k: usize) -> Self {
        Self {
            k,
            items: Vec::with_capacity(k + 1),
            floor: f32::NEG_INFINITY,
        }
    }

    fn push(&mut self, score: f32, block: i64, slot: usize) {
        if self.items.len() == self.k && score <= self.floor {
            return;
        }
        self.items.push((score, block, slot));
        if self.items.len() > self.k {
            let (min, _) = self
                .items
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .map(|(i, x)| (i, x.0))
                .expect("not empty");
            self.items.swap_remove(min);
        }
        if self.items.len() == self.k {
            self.floor = self.items.iter().map(|x| x.0).fold(f32::INFINITY, f32::min);
        }
    }

    fn into_sorted(mut self) -> Vec<(f32, i64, usize)> {
        self.items.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.items
    }
}

#[cfg(test)]
#[path = "vectors_tests.rs"]
mod tests;
