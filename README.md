# Rust job desk

A local job search and application queue for India-based engineers. Scans public Himalayas search results and top-level posts in the latest Hacker News Who is hiring thread. The ranking and drafts use deterministic rules and profile text. No external model receives your information.

## React + Rust workspace

Use Node 22, current stable Rust, SQLite and OpenSSL development libraries. Run commands from the checkout root.

    ./dev.sh

Open http://127.0.0.1:5174. Vite proxies /api to the loopback Axum server on port 8081. The first launch creates private/profile.json from the example if absent. Replace example details before scanning. The React client uses TanStack Query, TypeScript, Tailwind and Lucide.

Use **Scan jobs** for a manual refresh. Search by technology, company or title, filter remote eligibility and advertised pay, sort results, review the source and copy a draft. Save, dismiss and mark applied only update local SQLite records. The web app cannot submit applications. No scheduled tasks start with the app.

For a single production process, with private/profile.json configured:

    (cd client && npm ci && npm run build)
    cargo run --manifest-path server/Cargo.toml --release -- serve

Open http://127.0.0.1:8081. Keep this single-user app on loopback. The API exposes personal application drafts without login. Do not expose it over a public tunnel.

| Endpoint | Behavior |
| --- | --- |
| GET /api/jobs | Current matches and tracked jobs |
| POST /api/scan | Fetch listings and update ranks |
| POST /api/jobs/{id} | JSON status of pending, saved, skip or applied |

POST requests require X-Job-Desk: 1. The server only accepts localhost or 127.0.0.1 on port 8081.

The private directory contains personal data and a SQLite history. It is excluded from Git. Keep credentials in your environment. The HTML is a local snapshot. Review the posting, location, required experience, instructions, email and PDF before applying. Check the advertised salary is actually base pay. The search samples a page per keyword and misses some listings. Scores are ranking points, not probabilities. Unknown salaries remain visible. Geographic and experience filters are heuristic.

## Commands

The optional CLI includes real email delivery. Run with cargo run --manifest-path server/Cargo.toml -- followed by the command. IDs appear on each card.

- scan refreshes the queue without sending. review rebuilds the page from local data.
- skip 17 dismisses a listing. applied 18 records a completed external application. Use the listing link and draft for employer forms. The agent does not fill web forms, sign into social networks or answer screening questions.
- send 19 sends a real message with the selected attachment to a posting that gives explicit email instructions. Requires SMTP_HOST, SMTP_USER and SMTP_PASSWORD in the environment for implicit TLS on port 465. Use an app password. This command is explicit individual approval, independent of automatic mode.
- enable-auto requires at least one sent or manually completed application and a nonempty allowed_domains list of exact trusted employer email domains. Only newly discovered IDs can qualify. Require remote, listed India/global access, qualifying structured annual USD minimum, skill fit, an explicit application email and no detected review flags. A domain match does not authenticate the author. Verify employers before trusting them. HN pay is unstructured so HN never auto-sends.
- run scans once and submits only if enabled. watch runs immediately and repeats every six hours while the process stays alive. Stop with Ctrl-C. disable-auto turns off future automatic cycles. Profile or attachment changes invalidate the approval fingerprint. Re-scan after edits.
- Default limit is three email attempts per rolling day and one per recipient in 30 days. URLs are unique. Uncertain SMTP results or interrupted sends stay locked. Check sent mail before manually reconciling. SMTP acceptance is not confirmation of hiring-system receipt.

## Checks

    (cd server && cargo fmt --check && cargo test && cargo clippy --all-targets -- -D warnings)
    (cd client && npm run typecheck && npm run lint && npm run build)

With Chrome installed and the production server running, run `cd client && npx playwright test`. The browser tests replace API responses with fixtures. The Rust email test builds a message in memory. Tests never contact employers.

GitHub Actions runs client and server checks, Gitleaks, dependency checks and release-please. Release PRs require GitHub Actions pull-request permissions in the repository.
