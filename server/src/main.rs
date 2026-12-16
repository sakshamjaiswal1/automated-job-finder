mod api;
mod feeds;
mod send;
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::Path};
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn matches_text(pattern: &str, s: &str) -> bool {
    Regex::new(pattern).unwrap().is_match(s)
}
#[derive(Deserialize, Serialize)]
struct Profile {
    name: String,
    email: String,
    links: Vec<String>,
    intro: String,
    proof: BTreeMap<String, String>,
    resumes: BTreeMap<String, String>,
    directory: String,
    target: u64,
    daily_limit: u32,
    allowed_domains: Vec<String>,
}
#[derive(Serialize, Deserialize, Default, Clone)]
struct Job {
    title: String,
    company: String,
    url: String,
    body: String,
    remote: bool,
    india: bool,
    salary: u64,
    date: i64,
}
#[derive(Serialize, Deserialize)]
struct Card {
    job: Job,
    score: i32,
    skills: Vec<String>,
    file: String,
    letter: String,
    to: String,
    auto: bool,
}
fn recipient(s: &str) -> String {
    let re=Regex::new(r"(?i)\b(?:apply (?:by email )?(?:at|to|via)|send (?:your |a )?(?:resume|cv|application) to)\s*:?\s*([a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,})\b").unwrap();
    let mut all = re.captures_iter(s);
    let first = all.next().map(|c| c[1].to_lowercase()).unwrap_or_default();
    if all.next().is_some() {
        String::new()
    } else {
        first
    }
}
fn rank(p: &Profile, j: Job) -> Option<Card> {
    let title = j.title.to_lowercase();
    if !j.url.starts_with("https://")
        || url::Url::parse(&j.url).is_err()
        || j.company.is_empty()
        || j.date < now() - 45 * 86400
        || j.date > now() + 86400
    {
        return None;
    }
    if !matches_text(
        r"engineer|developer|full.?stack|frontend|backend|devops|software|programmer|architect",
        &title,
    ) || matches_text(
        r"\b(intern|junior|recruiter|sales|support|manager|marketing|mechanical|electrical|civil|qa|test engineer|us only|us-only|us citizens|europe only)\b",
        &title,
    ) {
        return None;
    }
    if matches_text(
        r"\bremote[ (:/,–-]*(?:in |within |from )?(?:the )?(?:us|usa|eu|uk|united states|canada|europe|americas|latam|emea|north america)\b|\b(?:us|usa|eu|uk|canada|europe|north america)[ ):/,–-]+remote\b",
        &title,
    ) {
        return None;
    }
    let body = j.body.to_lowercase();
    let s = format!("{title} {body}");
    if matches_text(
        r"\b(united states|us|usa|uk|canada|europe|eu) only\b|must (?:live|be based|reside) in (?:the )?(?:us\b|united states|canada|uk\b|europe)",
        &s,
    ) {
        return None;
    }
    let groups = [
        ("Full stack", "full[ -]?stack"),
        ("React", r"\breact\b"),
        ("Next.js", r"next\.?js"),
        ("TypeScript", "typescript"),
        ("Node.js", r"node\.?js"),
        ("PostgreSQL", "postgres"),
        ("MongoDB", "mongo"),
        ("Rust", r"\brust\b"),
        ("Web3", "web3|defi|blockchain|solidity|ethereum|crypto"),
        ("Quant", "quantitative|trading|backtest"),
        ("AI tools", r"\bai\b|llm|\bmcp\b|agentic"),
        (
            "Infrastructure",
            "devops|infrastructure|ci/cd|platform engineer",
        ),
        ("React Native", "react native"),
        ("Backend", "back[ -]?end"),
        ("Frontend", "front[ -]?end"),
    ];
    let mut skills = vec![];
    let mut fit = 0;
    for (name, pattern) in groups {
        let re = Regex::new(pattern).unwrap();
        if re.is_match(&s) {
            skills.push(name.to_string());
            fit += if re.is_match(&title) { 12 } else { 4 }
        }
    }
    if fit < 8 {
        return None;
    }
    let has = |key: &str| skills.iter().any(|x| x == key);
    let kind = if has("React Native") {
        "mobile"
    } else if has("Web3") {
        "web3"
    } else {
        "web"
    };
    let proof = if kind == "web"
        && (has("Rust") || has("Quant") || has("Infrastructure") || has("AI tools"))
    {
        "systems"
    } else {
        kind
    };
    let stretch = matches_text(
        r"\b(?:[7-9]|1[0-9])\+? years (?:of )?(?:[a-z -]{0,35})experience",
        &body,
    );
    if stretch {
        skills.push("Check experience requirement (7+ years)".into())
    }
    let score = fit.min(55) - if stretch { 15 } else { 0 }
        + if j.remote { 60 } else { 0 }
        + if j.india { 20 } else { 0 }
        + if j.salary >= p.target {
            55
        } else if j.salary == 0 {
            5
        } else {
            0
        };
    let to = recipient(&j.body);
    let auto = !stretch
        && j.india
        && j.remote
        && j.salary >= p.target
        && fit >= 24
        && !to.is_empty()
        && !matches_text(
            "subject line|include .*subject|work authorization|visa sponsorship|security clearance|onsite|on-site|hybrid|time zone|timezone|cover letter|salary expectations",
            &body,
        );
    let letter = format!(
        "Hello {} team,\n\nI'm applying for the {} position. {}\n\n{}\n\nI'd welcome a conversation about the role and how I could contribute. I've attached my resume.\n\nBest,\n{}\n{}",
        j.company,
        j.title,
        p.intro,
        p.proof.get(proof)?,
        p.name,
        p.links.join("\n")
    );
    Some(Card {
        job: j,
        score,
        skills,
        file: p.resumes.get(kind)?.clone(),
        letter,
        to,
        auto,
    })
}
fn esc(s: &str) -> String {
    html_escape::encode_double_quoted_attribute(s).into_owned()
}
fn review(db: &Connection, p: &Profile) -> Result<()> {
    let mut q =
        db.prepare("SELECT id,data,status FROM jobs WHERE seen>? AND seen>=(SELECT max(seen) FROM jobs)-5 ORDER BY score DESC,id")?;
    let mut page = String::from(
        r#"<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>Job desk</title><style>body{background:#f2f5f4;color:#172c33;font:16px/1.5 system-ui;max-width:900px;margin:5vw auto;padding:12px}article{background:white;padding:22px;border-radius:16px;margin:14px 0}a,summary{color:#006f60;cursor:pointer}pre{white-space:pre-wrap;font:inherit}small{letter-spacing:1px}h2{margin:6px 0}b{color:#804721}</style><small>CAREER / INDIA</small><h1>Application desk</h1>"#,
    );
    page.push_str(r#"<input type="search" style="width:100%;padding:14px;font-size:16px" placeholder="Filter by skill, company or title" oninput="for(const a of document.querySelectorAll('article'))a.hidden=!a.textContent.toLowerCase().includes(this.value.toLowerCase())"><p>Source listings via Himalayas and Hacker News. Confirm location and pay before applying.</p>"#);
    let mut count = 0;
    let mut email_count = 0;
    let mut high = 0;
    for row in q.query_map([now() - 86400], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (id, data, status) = row?;
        let c: Card = serde_json::from_str(&data)?;
        let j = c.job;
        email_count += usize::from(!c.to.is_empty());
        high += usize::from(j.salary >= p.target);
        let pay = if j.salary > 0 {
            format!("USD {:} minimum / year", j.salary)
        } else {
            "USD floor unverified".into()
        };
        let route = if c.to.is_empty() {
            "Open listing to apply manually".into()
        } else {
            format!("Email draft → {}", esc(&c.to))
        };
        page += &format!(
            "<article><small>#{id} · {status} · SCORE {} · {} · {} · {pay}</small><h2><a rel=noreferrer href=\"{}\">{}</a></h2><strong>{}</strong><p>{}</p><b>{route}</b> · {}<details><summary>Application draft</summary><pre>{}</pre></details><details><summary>Source description</summary><p>{}</p></details></article>",
            c.score,
            if j.remote { "Remote" } else { "Local" },
            if j.india {
                "India / global listed"
            } else {
                "Check location"
            },
            esc(&j.url),
            esc(&j.title),
            esc(&j.company),
            esc(&c.skills.join(" · ")),
            esc(&c.file),
            esc(&c.letter),
            esc(&j.body)
        );
        count += 1;
    }
    let heading = format!(
        "</h1><p>{count} matches · {high} advertised USD floors at or above ${} · {email_count} direct email routes</p>",
        p.target
    );
    fs::write("private/review.html", page.replacen("</h1>", &heading, 1))?;
    println!(
        "{count} recent matches · private/review.html · target USD {}+",
        p.target
    );
    Ok(())
}
fn scan(db: &Connection, p: &Profile) -> Result<()> {
    let mut cards: Vec<_> = feeds::scan()?
        .into_iter()
        .filter_map(|j| rank(p, j))
        .collect();
    cards.sort_by_key(|c| std::cmp::Reverse(c.score));
    for c in cards {
        db.execute("INSERT INTO jobs(url,data,score,seen,status) VALUES(?,?,?,?,'pending') ON CONFLICT(url) DO UPDATE SET data=excluded.data,score=excluded.score,seen=excluded.seen WHERE status='pending'",params![c.job.url,serde_json::to_string(&c)?,c.score,now()])?;
    }
    Ok(())
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("watch") {
        let exe = std::env::current_exe()?;
        loop {
            let status = std::process::Command::new(&exe).arg("run").status()?;
            if !status.success() {
                eprintln!("Cycle failed. Check errors above. Next scan in six hours.")
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
        }
    }
    let p: Profile = serde_json::from_slice(
        &fs::read("private/profile.json").context("Set up private/profile.json first")?,
    )?;
    let db = Connection::open("private/desk.sqlite")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY,url TEXT UNIQUE,data TEXT,score INTEGER,seen INTEGER,status TEXT,stamp INTEGER,recipient TEXT); CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY,v TEXT);")?;
    match args.first().map(String::as_str) {
        Some("serve") => return api::serve(),
        Some("scan") => scan(&db, &p)?,
        Some("review") => (),
        Some("run") => {
            let start = now();
            scan(&db, &p)?;
            send::automatic(&db, &p, start)?
        }
        Some("enable-auto") => send::enable(&db, &p)?,
        Some("disable-auto") => {
            db.execute("DELETE FROM settings", [])?;
        }
        Some(cmd @ ("send" | "skip" | "applied")) => {
            for arg in &args[1..] {
                let id: i64 = arg.parse()?;
                if cmd == "send" {
                    send::deliver(&db, &p, id, false)?
                } else {
                    ensure!(
                        db.execute(
                            "UPDATE jobs SET status=?,stamp=? WHERE id=? AND status='pending'",
                            params![cmd, now(), id]
                        )? == 1,
                        "not pending"
                    );
                }
            }
        }
        _ => bail!(
            "scan | review | send ID ... | skip ID ... | applied ID ... | enable-auto | disable-auto | run | watch"
        ),
    }
    review(&db, &p)
}
