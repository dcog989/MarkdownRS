use crate::utils::MutexExt;
use std::path::Path;
use std::sync::Mutex;

macro_rules! lock_conn {
    ($self:expr) => {
        crate::utils::MutexExt::lock_or_recover(&*$self.conn)
    };
}

mod bookmarks;
mod database;
mod file_history;
mod migrations;
mod schema;
mod session;

pub use bookmarks::{Bookmark, BookmarkStore};
pub use database::Database;
pub use file_history::FileHistoryStore;
pub use session::{SessionData, SessionStore, TabData, TabState};

/// Removes rows whose `path` column no longer exists on disk.
/// `id_column` is the column used to identify rows for deletion (e.g. `id` or `path`).
/// Returns the paths of the deleted rows (may contain duplicates when several
/// rows share one path).
///
/// With `dry_run` the same paths are returned but nothing is deleted, so the
/// caller can show the user what would go before committing. A missing path is
/// also what an unmounted drive looks like, so a preview is the only safe way
/// to tell the two apart.
///
/// `only` limits the deletion to paths the user was actually shown. Without it
/// the second pass decides again, and a drive that drops between the preview
/// and the confirm loses every row under it.
///
/// Takes the connection handle rather than a lock guard: statting user paths
/// happens between two short lock windows, so an unreachable mount cannot stall
/// every other query.
fn delete_orphans(
    conn: &Mutex<rusqlite::Connection>,
    table_name: &str,
    id_column: &str,
    dry_run: bool,
    only: Option<&[String]>,
) -> anyhow::Result<Vec<String>> {
    fn pair(row: &rusqlite::Row<'_>) -> rusqlite::Result<(String, String)> {
        Ok((row.get(0)?, row.get(1)?))
    }

    // Filter in SQL so the confirm pass stats only the paths the user agreed
    // to, not every row again.
    let only_json = only.map(serde_json::to_string).transpose()?;

    let entries: Vec<(String, String)> = {
        let conn = conn.lock_or_recover();
        let sql = if only_json.is_some() {
            format!(
                "SELECT {id_column}, path FROM {table_name}
                 WHERE path IN (SELECT value FROM json_each(?1))"
            )
        } else {
            format!("SELECT {id_column}, path FROM {table_name}")
        };
        let mut stmt = conn.prepare(&sql)?;
        match &only_json {
            Some(json) => stmt
                .query_map([json], pair)?
                .collect::<rusqlite::Result<Vec<(String, String)>>>()?,
            None => stmt
                .query_map([], pair)?
                .collect::<rusqlite::Result<Vec<(String, String)>>>()?,
        }
    };

    let dead: Vec<(String, String)> = entries
        .into_iter()
        .filter(|(_, path)| is_missing(Path::new(path)))
        .collect();

    if dead.is_empty() {
        return Ok(Vec::new());
    }
    if dry_run {
        return Ok(dead.into_iter().map(|(_, path)| path).collect());
    }

    // One parameter for the whole id list, so no batch size or bound-parameter
    // ceiling applies; the single statement is also all-or-nothing.
    let ids_json = serde_json::to_string(&dead.iter().map(|(id, _)| id).collect::<Vec<_>>())?;
    let conn = conn.lock_or_recover();
    let sql = format!("DELETE FROM {table_name} WHERE {id_column} IN (SELECT value FROM json_each(?1))");
    conn.execute(&sql, [&ids_json])?;

    Ok(dead.into_iter().map(|(_, path)| path).collect())
}

/// Only a definitive "not found" makes a row dead. Permission errors and
/// unreachable mounts (including a dangling symlink target) keep the row: the
/// entry is not provably gone, and deleting it loses history the user cannot
/// get back.
fn is_missing(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(_) => false,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::test_util::make_temp_dir;
    use std::fs;

    fn bookmark(id: &str, path: &str) -> Bookmark {
        Bookmark {
            id: id.to_string(),
            path: path.to_string(),
            title: "Title".to_string(),
            tags: Vec::new(),
            created: "2026-01-01".to_string(),
            last_accessed: None,
        }
    }

    #[test]
    fn deletes_only_rows_whose_path_is_definitively_gone() {
        let dir = make_temp_dir("orphans");
        let db = Database::new(dir.join("db.sqlite")).unwrap();
        let live = dir.join("live.md");
        let gone = dir.join("gone.md");
        fs::write(&live, "x").unwrap();

        db.bookmarks()
            .add_bookmark(&bookmark("live", &live.to_string_lossy()))
            .unwrap();
        db.bookmarks()
            .add_bookmark(&bookmark("gone", &gone.to_string_lossy()))
            .unwrap();

        let deleted = db.bookmarks().delete_orphan_bookmarks(false, None).unwrap();

        assert_eq!(deleted, vec![gone.to_string_lossy().to_string()]);
        let left = db.bookmarks().get_all_bookmarks().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].path, live.to_string_lossy().to_string());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dry_run_lists_orphans_without_deleting_them() {
        let dir = make_temp_dir("orphans-dry-run");
        let db = Database::new(dir.join("db.sqlite")).unwrap();
        let live = dir.join("live.md");
        let gone = dir.join("gone.md");
        fs::write(&live, "x").unwrap();

        db.bookmarks()
            .add_bookmark(&bookmark("live", &live.to_string_lossy()))
            .unwrap();
        db.bookmarks()
            .add_bookmark(&bookmark("gone", &gone.to_string_lossy()))
            .unwrap();

        let listed = db.bookmarks().delete_orphan_bookmarks(true, None).unwrap();

        assert_eq!(listed, vec![gone.to_string_lossy().to_string()]);
        assert_eq!(
            db.bookmarks().get_all_bookmarks().unwrap().len(),
            2,
            "a dry run must not delete rows"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn deletes_only_the_paths_the_user_was_shown() {
        let dir = make_temp_dir("orphans-previewed");
        let db = Database::new(dir.join("db.sqlite")).unwrap();
        let shown = dir.join("shown.md");
        let hidden = dir.join("hidden.md");

        db.bookmarks()
            .add_bookmark(&bookmark("shown", &shown.to_string_lossy()))
            .unwrap();
        db.bookmarks()
            .add_bookmark(&bookmark("hidden", &hidden.to_string_lossy()))
            .unwrap();

        let previewed = vec![shown.to_string_lossy().to_string()];
        let deleted = db.bookmarks().delete_orphan_bookmarks(false, Some(&previewed)).unwrap();

        assert_eq!(deleted, previewed);
        let left = db.bookmarks().get_all_bookmarks().unwrap();
        assert_eq!(left.len(), 1, "a path the user never saw must survive");
        assert_eq!(left[0].path, hidden.to_string_lossy().to_string());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn keeps_rows_that_cannot_be_statted() {
        use std::os::unix::fs::PermissionsExt;

        let dir = make_temp_dir("orphan-eacces");
        let db = Database::new(dir.join("db.sqlite")).unwrap();
        let locked = dir.join("locked");
        fs::create_dir(&locked).unwrap();
        let kept = locked.join("kept.md");
        fs::write(&kept, "x").unwrap();

        db.bookmarks()
            .add_bookmark(&bookmark("kept", &kept.to_string_lossy()))
            .unwrap();

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::symlink_metadata(&kept).is_ok() {
            // Running with CAP_DAC_OVERRIDE (e.g. root): the permission error
            // cannot be produced, so there is nothing to assert.
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            fs::remove_dir_all(&dir).unwrap();
            return;
        }

        let deleted = db.bookmarks().delete_orphan_bookmarks(false, None).unwrap();

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            deleted.is_empty(),
            "row deleted despite an unreadable parent: {:?}",
            deleted
        );
        assert_eq!(db.bookmarks().get_all_bookmarks().unwrap().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
