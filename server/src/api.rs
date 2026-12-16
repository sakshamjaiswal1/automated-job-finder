use super::*;
use axum::{
    Json, Router,
    extract::{Path as Id, Request},
    http::StatusCode,
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use serde_json::{Value, json};
use tower_http::services::ServeDir;

type Reply = std::result::Result<Json<Value>, StatusCode>;
fn db() -> Result<Connection> {
    Ok(Connection::open("private/desk.sqlite")?)
}
fn profile() -> Result<Profile> {
    Ok(serde_json::from_slice(&fs::read("private/profile.json")?)?)
}
async fn blocking(f: impl FnOnce() -> Result<Value> + Send + 'static) -> Reply {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map(Json)
        .map_err(|e| {
            eprintln!("{e}");
            StatusCode::INTERNAL_SERVER_ERROR
        })
}
fn list(conn: &Connection, p: &Profile) -> Result<Value> {
    let mut stmt=conn.prepare("SELECT id,status,data,seen FROM jobs WHERE status!='pending' OR seen>=(SELECT max(seen) FROM jobs)-5 ORDER BY score DESC,id")?;
    let mut jobs = vec![];
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })? {
        let (id, status, data, seen) = row?;
        let card: Card = serde_json::from_str(&data)?;
        jobs.push(json!({"id":id,"status":status,"card":card,"seen":seen}));
    }
    Ok(json!({"jobs":jobs,"name":p.name,"target":p.target}))
}
async fn jobs() -> Reply {
    blocking(|| list(&db()?, &profile()?)).await
}
static SCAN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
async fn refresh() -> Reply {
    let lock = SCAN.try_lock().map_err(|_| StatusCode::CONFLICT)?;
    blocking(move || {
        let _lock = lock;
        scan(&db()?, &profile()?)?;
        Ok(json!({}))
    })
    .await
}
#[derive(Deserialize)]
struct Change {
    status: String,
}
fn update(conn: &Connection, id: i64, status: &str) -> Result<bool> {
    if !matches!(status, "pending" | "saved" | "skip" | "applied") {
        return Ok(false);
    }
    Ok(conn.execute("UPDATE jobs SET status=?,stamp=? WHERE id=? AND status IN ('pending','saved','skip','applied')",params![status,now(),id])?==1)
}
async fn change(Id(id): Id<i64>, Json(input): Json<Change>) -> Reply {
    let result = blocking(move || Ok(json!(update(&db()?, id, &input.status)?))).await?;
    if result.0 == false {
        return Err(StatusCode::CONFLICT);
    }
    Ok(result)
}
async fn local(req: Request, next: Next) -> std::result::Result<Response, StatusCode> {
    let headers = req.headers();
    if !matches!(
        headers.get("host").and_then(|v| v.to_str().ok()),
        Some("127.0.0.1:8081" | "localhost:8081")
    ) || (req.method() != "GET" && !headers.contains_key("x-job-desk"))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut res = next.run(req).await;
    res.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    Ok(res)
}
pub fn serve() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let app = Router::new()
            .route("/api/jobs", get(jobs))
            .route("/api/jobs/{id}", post(change))
            .route("/api/scan", post(refresh))
            .fallback_service(ServeDir::new("client/dist"))
            .layer(middleware::from_fn(local));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:8081").await?;
        println!("Job desk http://127.0.0.1:8081");
        axum::serve(listener, app).await?;
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tracking_only() -> Result<()> {
        let c = Connection::open_in_memory()?;
        c.execute_batch("CREATE TABLE jobs(id INTEGER,status TEXT,stamp INTEGER);INSERT INTO jobs VALUES(1,'pending',0),(2,'sent',0);")?;
        for status in ["saved", "skip", "pending", "applied"] {
            assert!(update(&c, 1, status)?)
        }
        assert!(!update(&c, 1, "sent")?);
        assert!(!update(&c, 2, "pending")?);
        Ok(())
    }
}
