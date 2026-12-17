//! Keep the SQL plugin for boot migrations only. Webviews cannot choose a
//! database URL, bypass the write barrier, or use a "select" to mutate rows.
use super::*;
use serde_json::Value;
fn query(app: &AppHandle, sql: &str, values: Vec<Value>, write: bool) -> Result<Vec<Value>> {
    let _permit = if write {
        Some(mutate(app).map_err(anyhow::Error::msg)?)
    } else {
        None
    };
    let conn = if write {
        super::super::util::open_db(app).map_err(anyhow::Error::msg)?
    } else {
        read_db(&directory(app).join(DB))?
    };
    let params = rusqlite::params_from_iter(
        values
            .into_iter()
            .map(data::to_sql)
            .collect::<Result<Vec<_>>>()?,
    );
    if write {
        ensure!(
            [
                "INSERT ",
                "UPDATE ",
                "DELETE ",
                "ALTER TABLE ",
                "CREATE INDEX ",
                "CREATE UNIQUE INDEX "
            ]
            .iter()
            .any(|prefix| sql.trim_start().starts_with(prefix)),
            "Unsupported library write"
        );
        conn.execute(sql, params)?;
        return Ok(vec![]);
    }
    conn.execute_batch("PRAGMA query_only=ON;")?;
    ensure!(
        matches!(sql.split_whitespace().next(), Some("SELECT" | "WITH")),
        "Unsupported library query"
    );
    let mut stmt = conn.prepare(sql)?;
    ensure!(stmt.readonly(), "A read-only query is required");
    let keys = stmt
        .column_names()
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let mut rows = stmt.query(params)?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let mut obj = serde_json::Map::new();
        for (index, key) in keys.iter().enumerate() {
            obj.insert(key.clone(), data::from_sql(row.get_ref(index)?)?);
        }
        result.push(Value::Object(obj));
    }
    Ok(result)
}
#[tauri::command(async)]
pub fn library_query(
    app: AppHandle,
    sql: String,
    values: Vec<Value>,
    write: bool,
) -> Result<Vec<Value>, String> {
    query(&app, &sql, values, write).map_err(|e| format!("{e:#}"))
}
