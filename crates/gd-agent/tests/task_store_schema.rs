mod task_store_util;

use gd_agent::TaskStore;
use rusqlite::{params, Connection};
use task_store_util::TempDir;

#[test]
fn schema_tables_columns_indexes_and_check() {
    let tmp = TempDir::new("schema");
    let path = tmp.join("tasks.sqlite");
    let store = TaskStore::open(&path).unwrap();
    assert_eq!(store.session(), "");
    assert!(store.list(None).unwrap().is_empty());
    assert!(store.active().unwrap().is_none());
    assert!(store.get(1).unwrap().is_none());
    assert_eq!(store.summary().unwrap(), "none");
    assert!(store.recent(10).unwrap().is_empty());
    assert!(store.notes(None, 10).unwrap().is_empty());
    assert_eq!(store.for_observe(0).unwrap(), (vec![], 0));
    store.close().unwrap();

    let conn = Connection::open(&path).unwrap();
    let mut tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type='table' \
             AND name IN ('tasks','notes','history') ORDER BY name",
        )
        .unwrap()
        .query_map(params![], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    tables.sort();
    assert_eq!(tables, vec!["history", "notes", "tasks"]);

    let columns = |table: &str| -> Vec<(String, String)> {
        let sql = format!("SELECT name, type FROM pragma_table_info('{table}') ORDER BY cid");
        conn.prepare(&sql)
            .unwrap()
            .query_map(params![], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(
        columns("tasks"),
        vec![
            ("id".into(), "INTEGER".into()),
            ("title".into(), "TEXT".into()),
            ("status".into(), "TEXT".into()),
            ("created".into(), "REAL".into()),
            ("updated".into(), "REAL".into()),
        ]
    );
    assert_eq!(
        columns("notes"),
        vec![
            ("id".into(), "INTEGER".into()),
            ("task_id".into(), "INTEGER".into()),
            ("text".into(), "TEXT".into()),
            ("created".into(), "REAL".into()),
        ]
    );
    assert_eq!(
        columns("history"),
        vec![
            ("id".into(), "INTEGER".into()),
            ("task_id".into(), "INTEGER".into()),
            ("session".into(), "TEXT".into()),
            ("kind".into(), "TEXT".into()),
            ("text".into(), "TEXT".into()),
            ("created".into(), "REAL".into()),
        ]
    );

    let mut indexes: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type='index' \
             AND tbl_name IN ('tasks','notes') ORDER BY name",
        )
        .unwrap()
        .query_map(params![], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    indexes.sort();
    assert_eq!(indexes, vec!["notes_by_task", "tasks_by_status"]);

    let tasks_sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='tasks'",
            params![],
            |row| row.get(0),
        )
        .unwrap();
    assert!(tasks_sql.contains("AUTOINCREMENT"));
    assert!(tasks_sql.contains("CHECK (status IN ('active','queued','done'))"));
    let err = conn
        .execute(
            "INSERT INTO tasks (title,status,created,updated) VALUES ('bad','nope',0,0)",
            params![],
        )
        .unwrap_err();
    assert!(err.to_string().contains("CHECK"), "{err}");
}
