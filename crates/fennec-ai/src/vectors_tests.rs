use super::*;

const DIMS: usize = 8;

fn chunk(file: &str, name: &str, line: u32) -> Chunk {
    Chunk {
        file: file.into(),
        start_line: line,
        end_line: line + 2,
        name: name.into(),
        kind: "method".into(),
        text: format!("method {name}"),
    }
}

/// A unit vector pointing mostly along axis `axis`.
fn unit(axis: usize, noise: f32) -> Vec<f32> {
    let mut v: Vec<f32> = (0..DIMS)
        .map(|i| {
            if i == axis {
                1.0
            } else {
                noise * (i as f32 + 1.0)
            }
        })
        .collect();
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= n);
    v
}

fn store(dir: &Path) -> VectorStore {
    VectorStore::open(&dir.join("v.db"), "model-a", DIMS).unwrap()
}

#[test]
fn quantization_round_trips_closely() {
    let v: Vec<f32> = (0..768)
        .map(|i| ((i * 37 % 101) as f32 - 50.0) / 50.0)
        .collect();
    let (q, scale) = quantize(&v);
    let max_err = v
        .iter()
        .zip(&q)
        .map(|(x, &y)| (x - f32::from(y) * scale).abs())
        .fold(0f32, f32::max);
    assert!(
        max_err <= scale / 2.0 + 1e-6,
        "error {max_err} > half a step {scale}"
    );
    assert_eq!(quantize(&[0.0; 4]), (vec![0; 4], 0.0));
}

#[test]
fn search_returns_the_closest_chunks_first() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = store(tmp.path());
    let items: Vec<(Chunk, Vec<f32>)> = (0..DIMS)
        .map(|axis| {
            (
                chunk("A.cpp", &format!("F{axis}"), axis as u32 * 10 + 1),
                unit(axis, 0.05),
            )
        })
        .collect();
    s.insert(&items).unwrap();
    assert_eq!(s.len().unwrap(), DIMS);

    let hits = s.search(&unit(3, 0.0)).unwrap();
    assert_eq!(hits.len(), DIMS, "fewer chunks than TOP_K: all of them");
    assert_eq!(hits[0].chunk.name, "F3");
    assert_eq!((hits[0].chunk.start_line, hits[0].chunk.end_line), (31, 33));
    let exact = unit(3, 0.05)[3];
    assert!(
        (hits[0].score - exact).abs() < 0.02,
        "{} vs {exact}",
        hits[0].score
    );
    assert!(hits[0].score > hits[1].score);
    assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
}

#[test]
fn only_the_top_k_are_kept_across_blocks() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = store(tmp.path());
    // More than a block: 2,500 chunks, the closest ones spread out.
    let items: Vec<(Chunk, Vec<f32>)> = (0..2500)
        .map(|i| {
            let axis = if i % 97 == 0 { 0 } else { 1 + i % (DIMS - 1) };
            (
                chunk(&format!("F{}.cpp", i % 7), &format!("S{i}"), 1),
                unit(axis, 0.01 * (i % 13) as f32),
            )
        })
        .collect();
    s.insert(&items[..1000]).unwrap();
    s.insert(&items[1000..]).unwrap();
    let hits = s.search(&unit(0, 0.0)).unwrap();
    assert_eq!(hits.len(), TOP_K);
    let along_0: Vec<_> = hits.iter().take(26).map(|h| h.chunk.name.clone()).collect();
    let expected = (0..2500).filter(|i| i % 97 == 0).count();
    assert_eq!(expected, 26);
    assert!(
        along_0
            .iter()
            .all(|n| n[1..].parse::<usize>().unwrap() % 97 == 0),
        "{along_0:?}"
    );
    let blocks: i64 = s
        .conn
        .query_row("SELECT count(*) FROM blocks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(blocks, 3);
}

#[test]
fn removed_chunks_disappear_and_their_slots_are_reused() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = store(tmp.path());
    s.insert(&[
        (chunk("A.cpp", "A1", 1), unit(0, 0.0)),
        (chunk("A.cpp", "A2", 5), unit(1, 0.0)),
        (chunk("B.cpp", "B1", 1), unit(2, 0.0)),
    ])
    .unwrap();
    assert_eq!(s.files().unwrap(), ["A.cpp", "B.cpp"]);
    let a = s.chunks_of_file("A.cpp").unwrap();
    assert_eq!(
        a.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["A1", "A2"]
    );
    assert_eq!(a[0].hash, chunk("A.cpp", "A1", 1).hash());

    s.remove_file("A.cpp").unwrap();
    assert_eq!(s.files().unwrap(), ["B.cpp"]);
    let hits = s.search(&unit(0, 0.0)).unwrap();
    assert_eq!(hits.len(), 1, "free slots are not results");
    assert_eq!(hits[0].chunk.name, "B1");

    s.insert(&[(chunk("C.cpp", "C1", 1), unit(0, 0.0))])
        .unwrap();
    let slot: (i64, i64) = s
        .conn
        .query_row(
            "SELECT block, slot FROM chunks WHERE name = 'C1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(slot, (0, 0), "the first free slot is reused");
    assert_eq!(s.search(&unit(0, 0.0)).unwrap()[0].chunk.name, "C1");
}

#[test]
fn another_model_or_dimension_count_rebuilds_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("v.db");
    {
        let mut s = VectorStore::open(&path, "model-a", DIMS).unwrap();
        s.insert(&[(chunk("A.cpp", "A1", 1), unit(0, 0.0))])
            .unwrap();
    }
    assert_eq!(
        VectorStore::open(&path, "model-a", DIMS)
            .unwrap()
            .len()
            .unwrap(),
        1
    );
    assert_eq!(
        VectorStore::open(&path, "model-b", DIMS)
            .unwrap()
            .len()
            .unwrap(),
        0
    );
    {
        let mut s = VectorStore::open(&path, "model-b", DIMS).unwrap();
        s.insert(&[(chunk("A.cpp", "A1", 1), unit(0, 0.0))])
            .unwrap();
    }
    assert_eq!(
        VectorStore::open(&path, "model-b", 16)
            .unwrap()
            .len()
            .unwrap(),
        0
    );
    // Not a store at all.
    std::fs::write(tmp.path().join("junk.db"), b"not sqlite").unwrap();
    assert!(
        VectorStore::open(&tmp.path().join("junk.db"), "m", DIMS)
            .unwrap()
            .is_empty()
            .unwrap()
    );
}

#[test]
fn a_vector_of_the_wrong_size_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = store(tmp.path());
    assert!(
        s.insert(&[(chunk("A.cpp", "A1", 1), vec![1.0; 3])])
            .is_err()
    );
    assert_eq!(s.len().unwrap(), 0);
    assert!(s.search(&[1.0; 3]).unwrap().is_empty());
}

#[test]
fn the_store_is_per_project() {
    let dir = AiDir::new(r"C:\ai");
    let a = vectors_path(&dir, Path::new(r"C:\Games\Powerz"));
    assert!(a.starts_with(r"C:\ai\vectors"));
    assert_eq!(a, vectors_path(&dir, Path::new("c:/games/powerz/")));
    assert_ne!(a, vectors_path(&dir, Path::new(r"C:\Games\Other")));
}

#[test]
fn a_version_1_store_is_migrated_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("v.db");
    {
        // A store as v0.8 wrote it: no stamps table, one chunk.
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        for (k, v) in [
            ("schema_version", "1"),
            ("model", "model-a"),
            ("dims", "8"),
            ("prepared", "1"),
        ] {
            conn.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", [k, v])
                .unwrap();
        }
        let mut s = VectorStore {
            conn,
            path: path.clone(),
            dims: DIMS,
        };
        s.insert(&[(chunk("A.cpp", "A1", 1), unit(0, 0.0))])
            .unwrap();
    }
    let mut s = store(tmp.path());
    assert_eq!(s.len().unwrap(), 1, "the vectors are kept");
    assert!(s.is_prepared().unwrap());
    assert_eq!(s.search(&unit(0, 0.0)).unwrap()[0].chunk.name, "A1");
    let version: String = s
        .conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    let stamp = FileStamp {
        modified: 1_700_000_000_000_000_000,
        size: 42,
    };
    s.set_stamps(&[("A.cpp".into(), stamp)]).unwrap();
    drop(s);
    let mut s = store(tmp.path());
    assert_eq!(s.stamp("A.cpp").unwrap(), Some(stamp));
    assert_eq!(s.known_files().unwrap(), ["A.cpp"]);
    s.remove_file("A.cpp").unwrap();
    assert_eq!(s.stamp("A.cpp").unwrap(), None);
}

#[test]
fn stamps_follow_the_files_and_are_cleared_with_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = store(tmp.path());
    let at = |modified| FileStamp { modified, size: 1 };
    s.set_stamps(&[("Empty.ini".into(), at(1)), ("A.cpp".into(), at(2))])
        .unwrap();
    s.insert(&[(chunk("A.cpp", "A1", 1), unit(0, 0.0))])
        .unwrap();
    assert_eq!(s.files().unwrap(), ["A.cpp"]);
    assert_eq!(s.known_files().unwrap(), ["A.cpp", "Empty.ini"]);
    s.set_stamps(&[("A.cpp".into(), at(3))]).unwrap();
    assert_eq!(s.stamp("A.cpp").unwrap(), Some(at(3)));
    s.clear().unwrap();
    assert!(s.known_files().unwrap().is_empty());
}

#[test]
fn file_stamps_come_from_the_metadata() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("a.txt");
    std::fs::write(&p, "abc").unwrap();
    let a = FileStamp::of(&std::fs::metadata(&p).unwrap()).unwrap();
    assert_eq!(a.size, 3);
    assert!(a.modified > 0);
    std::fs::write(&p, "abcd").unwrap();
    let b = FileStamp::of(&std::fs::metadata(&p).unwrap()).unwrap();
    assert_ne!(a, b);
}
