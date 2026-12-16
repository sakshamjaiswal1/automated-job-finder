use super::*;
use lettre::{
    Message, SmtpTransport, Transport,
    message::{Attachment, MultiPart, SinglePart, header::ContentType},
    transport::smtp::authentication::Credentials,
};
fn pdf(p: &Profile, file: &str) -> Result<Vec<u8>> {
    ensure!(
        Path::new(file).file_name().and_then(|s| s.to_str()) == Some(file),
        "invalid filename"
    );
    let bytes = fs::read(Path::new(&p.directory).join(file))?;
    ensure!(
        bytes.starts_with(b"%PDF-") && bytes.len() < 10000000,
        "invalid PDF"
    );
    Ok(bytes)
}
fn digest(p: &Profile) -> Result<String> {
    let mut h = Sha256::new();
    h.update(serde_json::to_vec(p)?);
    for file in p.resumes.values() {
        h.update(pdf(p, file)?)
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn allowed(p: &Profile, c: &Card) -> bool {
    c.auto
        && c.to
            .rsplit_once('@')
            .is_some_and(|(_, d)| p.allowed_domains.iter().any(|s| s == d))
}
pub fn enable(db: &Connection, p: &Profile) -> Result<()> {
    ensure!(
        db.query_row(
            "SELECT count(*) FROM jobs WHERE status IN ('sent','applied')",
            [],
            |r| r.get::<_, i64>(0)
        )? > 0,
        "Review and complete a first application before enabling"
    );
    ensure!(
        !p.allowed_domains.is_empty(),
        "Set trusted employer email domains in allowed_domains"
    );
    let hash = digest(p)?;
    db.execute(
        "INSERT OR REPLACE INTO settings VALUES ('auto',?||':'||(SELECT max(id) FROM jobs))",
        [hash],
    )?;
    Ok(())
}
pub fn automatic(db: &Connection, p: &Profile, start: i64) -> Result<()> {
    let mut stmt = db.prepare("SELECT v FROM settings WHERE k='auto'")?;
    let Some(setting) = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .next()
        .transpose()?
    else {
        return Ok(());
    };
    let (hash, after) = setting.split_once(':').context("auto config")?;
    ensure!(
        digest(p)? == hash,
        "Profile or PDFs changed. Review and enable again."
    );
    let mut q = db.prepare(
        "SELECT id,data FROM jobs WHERE status='pending' AND seen>=? AND id>? ORDER BY score DESC",
    )?;
    for row in q.query_map(params![start, after.parse::<i64>()?], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })? {
        let (id, data) = row?;
        let c = serde_json::from_str(&data)?;
        if allowed(p, &c) {
            deliver(db, p, id, true)?
        }
    }
    Ok(())
}
fn message(p: &Profile, c: &Card, bytes: Vec<u8>) -> Result<Message> {
    Ok(Message::builder()
        .from(p.email.parse()?)
        .to(c.to.parse()?)
        .subject(format!("Application for {} — {}", c.job.title, p.name))
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::plain(c.letter.clone()))
                .singlepart(
                    Attachment::new("Resume.pdf".into())
                        .body(bytes, ContentType::parse("application/pdf")?),
                ),
        )?)
}
pub fn deliver(db: &Connection, p: &Profile, id: i64, auto: bool) -> Result<()> {
    let data: String = db
        .query_row(
            "SELECT data FROM jobs WHERE id=? AND status='pending' AND seen>=(SELECT max(seen) FROM jobs)-5 AND seen>?",
            params![id, now() - 86400],
            |r| r.get(0),
        )
        .context("Scan again or check application status")?;
    let c: Card = serde_json::from_str(&data)?;
    ensure!(
        !c.to.is_empty() && (!auto || allowed(p, &c)),
        "Manual review required"
    );
    let msg = message(p, &c, pdf(p, &c.file)?)?;
    let smtp = SmtpTransport::relay(&std::env::var("SMTP_HOST")?)?
        .credentials(Credentials::new(
            std::env::var("SMTP_USER")?,
            std::env::var("SMTP_PASSWORD")?,
        ))
        .build();
    let n=db.execute("UPDATE jobs SET status='sending',stamp=?,recipient=? WHERE id=? AND data=? AND status='pending' AND (SELECT count(*) FROM jobs WHERE stamp>? AND status IN ('sent','sending','uncertain'))<? AND NOT EXISTS(SELECT 1 FROM jobs WHERE recipient=? AND stamp>?)",params![now(),c.to,id,data,now()-86400,p.daily_limit,c.to,now()-30*86400])?;
    if n == 0 && auto {
        return Ok(());
    }
    ensure!(n == 1, "Duplicate, changed application or daily limit");
    let result = smtp.send(&msg);
    db.execute(
        "UPDATE jobs SET status=? WHERE id=?",
        params![if result.is_ok() { "sent" } else { "uncertain" }, id],
    )?;
    result.context("Check sent mail before any manual retry")?;
    println!("Submitted #{id}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> Profile {
        serde_json::from_str(include_str!("../../profile.example.json")).unwrap()
    }
    fn job() -> Job {
        Job {
            company: "Acme".into(),
            title: "Full Stack React Engineer".into(),
            date: now(),
            body: "TypeScript and PostgreSQL. Send your resume to jobs@example.org.".into(),
            remote: true,
            india: true,
            salary: 100000,
            url: "https://example.org/open".into(),
        }
    }
    #[test]
    fn preview_email() {
        let c = rank(&profile(), job()).unwrap();
        let raw = String::from_utf8(
            message(&profile(), &c, b"%PDF-fixture".to_vec())
                .unwrap()
                .formatted(),
        )
        .unwrap();
        assert!(
            raw.contains("To: jobs@example.org")
                && raw.contains("Resume.pdf")
                && raw.contains("application/pdf")
        );
    }
    #[test]
    fn gating() {
        let mut p = profile();
        let c = rank(&p, job()).unwrap();
        assert!(!allowed(&p, &c));
        p.allowed_domains.push("example.org".into());
        assert!(allowed(&p, &c));
        for j in [
            Job {
                salary: 99999,
                ..job()
            },
            Job {
                india: false,
                ..job()
            },
            Job {
                remote: false,
                ..job()
            },
            Job {
                body: "contact help@example.org".into(),
                ..job()
            },
        ] {
            assert!(!allowed(&p, &rank(&p, j).unwrap()))
        }
    }
    #[test]
    fn route() {
        for (title, file) in [
            ("React Native Developer", "mobile.pdf"),
            ("Blockchain Engineer", "web3.pdf"),
            ("Frontend Engineer", "web.pdf"),
        ] {
            assert_eq!(
                rank(
                    &profile(),
                    Job {
                        title: title.into(),
                        ..job()
                    }
                )
                .unwrap()
                .file,
                file
            )
        }
    }
    #[test]
    fn exclusions() {
        for j in [
            Job {
                title: "Frontend Engineer US only".into(),
                ..job()
            },
            Job { date: 0, ..job() },
            Job {
                url: "javascript:alert(1)".into(),
                ..job()
            },
        ] {
            assert!(rank(&profile(), j).is_none())
        }
        assert_eq!(
            recipient("Apply to a@example.org or apply to b@example.org"),
            ""
        );
    }

    #[test]
    fn regional_restrictions() {
        for region in ["REMOTE US", "REMOTE (EU)", "US – Remote and Hybrid"] {
            assert!(
                rank(
                    &profile(),
                    Job {
                        title: format!("Software Engineer | {region}"),
                        ..job()
                    }
                )
                .is_none()
            );
        }
    }
    #[test]
    fn first_batch_and_automatic_gate() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE jobs(id INTEGER PRIMARY KEY,status TEXT); INSERT INTO jobs VALUES(1,'pending')")?;
        let mut p = profile();
        p.allowed_domains.push("example.org".into());
        assert!(
            enable(&db, &p)
                .unwrap_err()
                .to_string()
                .contains("first application")
        );
        Ok(())
    }
}
