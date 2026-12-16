import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  ArrowUpRight,
  Bookmark,
  Check,
  Compass,
  Copy,
  FileText,
  Globe2,
  RefreshCw,
  Search,
  X,
  ArrowLeft,
} from "lucide-react";
import "./style.css";

type Row = {
  id: number;
  status: string;
  seen: number;
  card: {
    score: number;
    letter: string;
    file: string;
    skills: string[];
    job: {
      company: string;
      title: string;
      url: string;
      body: string;
      date: number;
      remote: boolean;
      india: boolean;
      salary: number;
    };
  };
};
type Desk = { name: string; target: number; jobs: Row[] };
async function api(path: string, body?: object) {
  const r = await fetch(
    "/api/" + path,
    body
      ? {
          method: "POST",
          headers: { "Content-Type": "application/json", "X-Job-Desk": "1" },
          body: JSON.stringify(body),
        }
      : {},
  );
  if (!r.ok)
    throw Error("Request failed. Check the Rust server and try again.");
  return r.json();
}
const tabs = ["Inbox", "Saved", "Applied", "Dismissed"];
function bucket(r: Row) {
  return (
    (
      {
        pending: "Inbox",
        saved: "Saved",
        skip: "Dismissed",
        applied: "Applied",
        sent: "Applied",
      } as Record<string, string>
    )[r.status] ?? "History"
  );
}
const money = (n: number) =>
  n ? "$" + n.toLocaleString("en-US") + "+" : "Pay undisclosed";
function Logo({ name }: { name: string }) {
  return (
    <span
      className="logo"
      style={{
        background: ["#d3f2e5", "#ffdfc2", "#dadffc", "#f7d4de", "#d9eafb"][
          name.length % 5
        ],
      }}
    >
      {name.slice(0, 2).toUpperCase()}
    </span>
  );
}
export default function App() {
  const cache = useQueryClient();
  const { data, error } = useQuery<Desk>({
    queryKey: ["jobs"],
    queryFn: () => api("jobs"),
  });
  const action = useMutation({
    mutationFn: ({ id, status }: { id?: number; status?: string }) =>
      id ? api("jobs/" + id, { status }) : api("scan", {}),
    onSuccess: () => cache.invalidateQueries({ queryKey: ["jobs"] }),
  });
  const [tab, T] = useState("Inbox"),
    [query, Q] = useState(""),
    [geo, G] = useState("All locations"),
    [paid, P] = useState(false),
    [selected, S] = useState(0),
    [draft, D] = useState(false),
    [copy, C] = useState("Copy draft"),
    [sort, O] = useState("Best match");
  if (!data)
    return <div className="p-12">{error?.message ?? "Loading your desk…"}</div>;
  const { jobs, name, target } = data;
  const rows = jobs
    .filter((r) => {
      const { job: j, skills } = r.card;
      return (
        bucket(r) === tab &&
        (!paid || j.salary >= target) &&
        (geo === "All locations" ||
          (j.remote && (geo === "Remote" || j.india))) &&
        [j.title, j.company, ...skills]
          .join(" ")
          .toLowerCase()
          .includes(query.trim().toLowerCase())
      );
    })
    .sort((a, b) =>
      sort === "Newest"
        ? b.card.job.date - a.card.job.date
        : sort === "Highest pay"
          ? b.card.job.salary - a.card.job.salary
          : b.card.score - a.card.score,
    );
  const row = rows.find((r) => r.id === selected) ?? rows[0],
    card = row?.card,
    j = card?.job;
  const pick = (id = 0) => {
    S(id);
    D(false);
    C("Copy draft");
  };
  const change = (status: string) =>
    action.mutate({ id: row.id, status }, { onSuccess: () => pick() });
  const scan = action.isPending && !action.variables?.id;
  const seen = Math.max(...jobs.map((r) => r.seen));
  return (
    <>
      <header>
        <div className="wrap flex items-center gap-3">
          <Compass size={28} color="#83e9b4" />
          <strong>Scout</strong>
          <span className="brand"> / &nbsp; Job desk</span>
          <span className="ml-auto text-sm">{name}</span>
          <span className="avatar">{name[0]}</span>
        </div>
      </header>
      <main className="wrap">
        <section className="flex items-center justify-between gap-2">
          <div>
            <h1>Opportunities</h1>
            <p>
              {jobs.length
                ? "Last scan · " +
                  new Date(seen * 1000).toLocaleString("en-IN", {
                    day: "numeric",
                    month: "short",
                    hour: "numeric",
                    minute: "2-digit",
                  })
                : "Run your first search"}{" "}
              &nbsp; · &nbsp; Manual review
            </p>
          </div>
          <button
            className="primary"
            disabled={action.isPending}
            onClick={() => action.mutate({})}
          >
            <RefreshCw size={16} className={scan ? "animate-spin" : ""} />
            {scan ? "Scanning…" : "Scan jobs"}
          </button>
        </section>
        {(action.error || error) && (
          <div role="alert">{(action.error || error)?.message}</div>
        )}
        <nav>
          {[
            ...tabs,
            ...(jobs.some((r) => bucket(r) === "History") ? ["History"] : []),
          ].map((t) => (
            <button
              key={t}
              aria-pressed={tab === t}
              onClick={() => {
                T(t);
                pick();
              }}
            >
              {t}
              <small>{jobs.filter((r) => bucket(r) === t).length}</small>
            </button>
          ))}
        </nav>
        <div className="tools">
          <label>
            <Search size={17} />
            <input
              placeholder="Search roles, companies or skills"
              value={query}
              onChange={(e) => {
                Q(e.target.value);
                pick();
              }}
            />
          </label>
          <select
            aria-label="Location"
            value={geo}
            onChange={(e) => {
              G(e.target.value);
              pick();
            }}
          >
            <option>All locations</option>
            <option>Remote</option>
            <option>Remote · India / global</option>
          </select>
          <button
            aria-pressed={paid}
            onClick={() => {
              P(!paid);
              pick();
            }}
          >
            {paid && <Check size={15} />}${target / 1000}k+ USD
          </button>
          <select
            aria-label="Order"
            value={sort}
            onChange={(e) => {
              O(e.target.value);
              pick();
            }}
          >
            <option>Best match</option>
            <option>Newest</option>
            <option>Highest pay</option>
          </select>
        </div>
        {!row ? (
          <div className="empty">
            No jobs in this view.{" "}
            <button
              onClick={() => {
                Q("");
                P(false);
                G("All locations");
                T("Inbox");
                pick();
              }}
            >
              Reset filters
            </button>
          </div>
        ) : (
          <div className={"desk " + (selected ? "open" : "")}>
            <aside key={tab + query + sort + geo + paid}>
              {rows.map((r) => {
                const a = r.card.job;
                return (
                  <button
                    key={r.id}
                    aria-pressed={r === row}
                    onClick={() => pick(r.id)}
                  >
                    <Logo name={a.company} />
                    <div className="min-w-0">
                      <p className="truncate">{a.company}</p>
                      <h3 className="line-clamp-2">{a.title}</h3>
                      <p>
                        {a.remote ? "Remote" : "Local"} · {money(a.salary)}
                      </p>
                    </div>
                    <small>{r.card.score} pts</small>
                  </button>
                );
              })}
            </aside>
            <article key={row.id}>
              <button className="back" onClick={() => pick()}>
                <ArrowLeft size={15} />
                Results
              </button>
              <div className="flex items-center gap-3">
                <Logo name={j.company} />
                <div>
                  <strong>{j.company}</strong>
                  <p>
                    {j.url.includes("ycombinator.com")
                      ? "Hacker News"
                      : "Himalayas"}{" "}
                    · {new Date(j.date * 1000).toLocaleDateString("en-IN")}
                  </p>
                </div>
              </div>
              <h2>{j.title}</h2>
              <p className="flex items-center gap-2">
                <Globe2 size={16} />
                {j.remote ? "Remote" : "Local"} ·{" "}
                {j.india ? "India / global listed" : "Check eligibility"} ·{" "}
                {money(j.salary)}
              </p>
              <div className="flex gap-2 flex-wrap my-5">
                <a
                  className="primary"
                  href={j.url}
                  target="_blank"
                  rel="noreferrer"
                >
                  View posting <ArrowUpRight size={16} />
                </a>
                {!["sending", "sent", "uncertain"].includes(row.status) && (
                  <>
                    {row.status !== "pending" && (
                      <button
                        disabled={action.isPending}
                        onClick={() => change("pending")}
                      >
                        Restore
                      </button>
                    )}
                    {row.status === "pending" && (
                      <button
                        disabled={action.isPending}
                        onClick={() => change("saved")}
                      >
                        <Bookmark size={15} />
                        Save
                      </button>
                    )}
                    {["saved", "pending"].includes(row.status) && (
                      <>
                        <button
                          disabled={action.isPending}
                          onClick={() => change("applied")}
                        >
                          <Check size={16} />
                          Mark applied
                        </button>
                        <button
                          disabled={action.isPending}
                          onClick={() => change("skip")}
                        >
                          <X size={16} />
                          Dismiss
                        </button>
                      </>
                    )}
                  </>
                )}
              </div>
              <div className="tags">
                {card.skills.map((s) => (
                  <span key={s}>{s}</span>
                ))}
              </div>
              <nav>
                <button aria-pressed={!draft} onClick={() => D(false)}>
                  Job details
                </button>
                <button aria-pressed={draft} onClick={() => D(true)}>
                  Application draft
                </button>
              </nav>
              {draft ? (
                <>
                  <div className="flex flex-wrap items-center gap-2 my-4">
                    <FileText size={16} />
                    {card.file}
                    <button
                      className="ml-auto"
                      onClick={async () => {
                        try {
                          await navigator.clipboard.writeText(card.letter);
                          C("Copied");
                        } catch {
                          C("Select text to copy");
                        }
                      }}
                    >
                      <Copy size={14} />
                      {copy}
                    </button>
                  </div>
                  <div className="body">{card.letter}</div>
                </>
              ) : (
                <div className="body">{j.body}</div>
              )}
            </article>
          </div>
        )}
      </main>
    </>
  );
}
