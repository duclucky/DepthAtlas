//! Maintenance process. The source is mounted read-only and never copied as a raw WAL file.
use crate::{
    Res, feed,
    recorder::{DAY, check},
};
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use std::{fs, path::Path};
fn backup(from: &Path, folder: &Path, day: i64) -> Res<i64> {
    let path = folder.join(format!("history-{}.sqlite3", day.rem_euclid(7)));
    let temp = folder.join("history-building.sqlite3");
    let src = Connection::open_with_flags(from, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| "SOURCE")?;
    src.execute_batch("PRAGMA trusted_schema=OFF;BEGIN")
        .map_err(|_| "BEGIN")?;
    let count: i64 = src
        .query_row(
            "SELECT count(*) FROM cycles WHERE ended IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .map_err(|_| "COUNT")?;
    check(count > 0)?;
    if temp.try_exists().map_err(|_| "STAT")? {
        fs::remove_file(&temp).map_err(|_| "TEMP")?;
    }
    src.backup(MAIN_DB, &temp, None::<fn(rusqlite::backup::Progress)>)
        .map_err(|_| "COPY")?;
    drop(src);
    let dst = Connection::open(&temp).map_err(|_| "OPEN")?;
    let mode: String = dst
        .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
        .map_err(|_| "MODE")?;
    let result: String = dst
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|_| "CHECK")?;
    let copied: i64 = dst
        .query_row(
            "SELECT count(*) FROM cycles WHERE ended IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .map_err(|_| "ROWS")?;
    check(mode == "delete" && result == "ok" && count == copied)?;
    drop(dst);
    fs::rename(temp, path).map_err(|_| "RENAME")?;
    Ok(count)
}
pub fn daily() -> Res<i64> {
    backup(
        Path::new(crate::recorder::DB),
        Path::new("/backup"),
        feed::now() / DAY,
    )
}
#[test]
fn snapshot_includes_wal_and_preserves_previous_on_empty() {
    let dir = std::env::temp_dir().join(format!(
        "da-snapshot-{}-{}",
        std::process::id(),
        feed::now()
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("source");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "PRAGMA journal_mode=WAL; CREATE TABLE cycles(ended INTEGER);INSERT INTO cycles VALUES(1)",
    )
    .unwrap();
    assert_eq!(backup(&path, &dir, 1), Ok(1));
    db.execute_batch("DELETE FROM cycles").unwrap();
    assert!(backup(&path, &dir, 8).is_err());
    let saved = dir.join("history-1.sqlite3");
    assert_eq!(
        Connection::open(&saved)
            .unwrap()
            .query_row("SELECT ended FROM cycles", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    drop(db);
    fs::remove_file(saved).unwrap();
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
