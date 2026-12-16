use super::*;
use reqwest::blocking::Client;
use serde_json::Value;
fn clean(s: &str) -> String {
    static TAG: std::sync::LazyLock<Regex> =
        std::sync::LazyLock::new(|| Regex::new("<[^>]*>").unwrap());
    html_escape::decode_html_entities(&TAG.replace_all(s, " "))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn get(c: &Client, url: &str) -> Result<Value> {
    Ok(c.get(url).send()?.error_for_status()?.json()?)
}
fn val(x: &Value) -> &str {
    x.as_str().unwrap_or("")
}
fn number(x: &Value) -> u64 {
    x.as_f64()
        .unwrap_or_else(|| val(x).parse().unwrap_or_default()) as u64
}
pub fn scan() -> Result<Vec<Job>> {
    let c = Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        .user_agent("RustJobFinder/0.1")
        .build()?;
    let mut jobs = vec![];
    for query in [
        "engineer",
        "engineer&minSalary=100000",
        "backend",
        "quantitative",
        "platform%20engineer",
        "react",
        "blockchain",
        "rust",
        "full%20stack",
        "devops",
        "ai%20engineer",
    ] {
        let url = format!("https://himalayas.app/jobs/api/search?country=IN&q={query}");
        match get(&c, &url) {
            Ok(v) => {
                for x in v["jobs"].as_array().into_iter().flatten() {
                    let expiry = number(&x["expiryDate"]);
                    if expiry > 0 && expiry < now() as u64 {
                        continue;
                    }
                    let locations = x["locationRestrictions"].to_string().to_lowercase();
                    if !matches!(locations.as_str(), "[]" | "null")
                        && !locations.contains("\"india\"")
                        && !locations.contains("worldwide")
                    {
                        continue;
                    }
                    let salary = if x["currency"] == "USD" && x["salaryPeriod"] == "annual" {
                        number(&x["minSalary"])
                    } else {
                        0
                    };
                    jobs.push(Job {
                        title: clean(val(&x["title"])),
                        company: clean(val(&x["companyName"])),
                        url: val(&x["guid"]).into(),
                        body: clean(val(&x["description"])),
                        remote: true,
                        india: locations.contains("\"india\"") || locations.contains("worldwide"),
                        salary,
                        date: number(&x["pubDate"]) as i64,
                    });
                }
            }
            Err(e) => eprintln!("{e}"),
        }
    }
    if let Err(e) = hn(&c, &mut jobs) {
        eprintln!("HN: {e}")
    }
    eprintln!("{} source records", jobs.len());
    ensure!(
        !jobs.is_empty(),
        "No feed results. Previous review retained."
    );
    Ok(jobs)
}
fn hn(c: &Client, jobs: &mut Vec<Job>) -> Result<()> {
    let stories = get(
        c,
        "https://hn.algolia.com/api/v1/search_by_date?tags=story,author_whoishiring&hitsPerPage=10",
    )?;
    let story = stories["hits"]
        .as_array()
        .context("stories")?
        .iter()
        .find(|x| val(&x["title"]).contains("Who is hiring?"))
        .context("no hiring thread")?;
    let id = val(&story["objectID"]);
    let comments = get(
        c,
        &format!("https://hn.algolia.com/api/v1/search?tags=comment,story_{id}&hitsPerPage=1000"),
    )?;
    for x in comments["hits"].as_array().context("comments")? {
        if x["parent_id"].as_u64() != id.parse::<u64>().ok() {
            continue;
        }
        let raw = val(&x["comment_text"]);
        let head = clean(raw.split("<p>").next().unwrap_or(""));
        let lower = head.to_lowercase();
        let company = head.split('|').next().unwrap_or("").trim();
        if !head.contains('|') || company.len() > 65 {
            continue;
        }
        let remote = lower.contains("remote") && !lower.contains("no remote");
        let india = matches_text(
            r"\b(india|worldwide|anywhere in the world|global)\b",
            &lower,
        );
        if !remote && !india {
            continue;
        }
        jobs.push(Job {
            title: head.chars().take(175).collect(),
            company: company.into(),
            url: format!(
                "https://news.ycombinator.com/item?id={}",
                val(&x["objectID"])
            ),
            body: clean(raw),
            remote,
            india,
            salary: 0,
            date: number(&x["created_at_i"]) as i64,
        });
    }
    Ok(())
}
