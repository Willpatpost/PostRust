import sqlite3
import json
import os
import shutil
import datetime
import re

LIVE = os.path.expanduser(r"~\.local\share\opencode")
TMP = os.path.join(os.path.expanduser("~"), "AppData", "Local", "Temp", "opencode")
ARCH = os.path.join(os.path.expanduser("~"), "Code", "GitHub", "PostRust-ergo-archive")
MAIN_ID = "ses_dcac11ec8ffen7yWc3pRBkBse6"

EXTRACTED_AT = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")

os.makedirs(TMP, exist_ok=True)
for f in ("opencode.db", "opencode.db-wal"):
    p = os.path.join(LIVE, f)
    if os.path.exists(p):
        shutil.copy2(p, os.path.join(TMP, f))

con = sqlite3.connect(os.path.join(TMP, "opencode.db"))
con.row_factory = sqlite3.Row


def jload(s):
    try:
        return json.loads(s)
    except Exception:
        return None


def iso(v):
    try:
        if v is None:
            return "-"
        v = int(v)
        if v > 10**12:
            v = v / 1000
        return datetime.datetime.fromtimestamp(v).strftime("%Y-%m-%d %H:%M")
    except Exception:
        return "-"


def slug(s):
    s = re.sub(r"[^A-Za-z0-9]+", "-", (s or "untitled")).strip("-").lower()
    return s[:50] or "untitled"


def ascii_safe(s):
    return (s or "").encode("ascii", "replace").decode()


main = con.execute("SELECT * FROM session_v2 WHERE id=?", (MAIN_ID,)).fetchone()
if main is None:
    cand = con.execute(
        "SELECT * FROM session_v2 WHERE title LIKE '%Ergo%' ORDER BY time_created"
    ).fetchall()
    if not cand:
        raise SystemExit("Ergo main session not found")
    main = cand[0]

# full descendant tree, breadth-first with generation labels
tree = []  # (generation, row)
frontier = [(0, main)]
while frontier:
    nxt = []
    for gen, row in frontier:
        kids = con.execute(
            "SELECT * FROM session_v2 WHERE parent_id=? ORDER BY time_created",
            (row["id"],),
        ).fetchall()
        for k in kids:
            tree.append((gen + 1, k))
            nxt.append((gen + 1, k))
    frontier = nxt

os.makedirs(os.path.join(ARCH, "raw"), exist_ok=True)
os.makedirs(os.path.join(ARCH, "reports"), exist_ok=True)


def load(sid):
    msgs = con.execute(
        "SELECT id, seq, type, time_created, data FROM session_message "
        "WHERE session_id=? ORDER BY seq",
        (sid,),
    ).fetchall()
    parts = con.execute(
        "SELECT message_id, ordinal, type, call_id, data FROM session_part "
        "WHERE session_id=? ORDER BY ordinal",
        (sid,),
    ).fetchall()
    by_msg = {}
    for p in parts:
        by_msg.setdefault(p["message_id"], []).append(p)
    return msgs, by_msg


def user_text(data):
    d = jload(data)
    if isinstance(d, dict) and isinstance(d.get("text"), str):
        return d["text"]
    return None


def part_text(data):
    d = jload(data)
    if isinstance(d, dict) and isinstance(d.get("text"), str):
        return d["text"]
    return None


def dump(sess, nn, gen, is_main):
    sid = sess["id"]
    msgs, by_msg = load(sid)
    n_parts = sum(len(v) for v in by_msg.values())

    raw_path = os.path.join(ARCH, "raw", "%02d-%s.jsonl" % (nn, sid))
    with open(raw_path, "w", encoding="utf-8") as f:
        for m in msgs:
            obj = {
                "id": m["id"],
                "seq": m["seq"],
                "type": m["type"],
                "time_created": m["time_created"],
                "data": jload(m["data"]),
                "parts": [
                    {
                        "ordinal": p["ordinal"],
                        "type": p["type"],
                        "call_id": p["call_id"],
                        "data": jload(p["data"]),
                    }
                    for p in by_msg.get(m["id"], [])
                ],
            }
            f.write(json.dumps(obj, ensure_ascii=False) + "\n")

    label = "MAIN CHAT" if is_main else "subagent (gen %d)" % gen
    md_path = os.path.join(
        ARCH, "reports", "%02d-%s%s.md" % (nn, slug(sess["title"]), "-main" if is_main else "")
    )
    L = []
    L.append("# %02d. %s" % (nn, sess["title"] or "untitled"))
    L.append("")
    L.append("- role: %s | agent: %s | model: %s" % (label, sess["agent"], sess["model"]))
    L.append("- session: `%s`" % sid)
    L.append("- parent: `%s`" % sess["parent_id"])
    L.append(
        "- created: %s | last activity: %s | idle outcome: %s"
        % (iso(sess["time_created"]), iso(sess["time_idle"] or sess["time_updated"]), sess["idle_outcome"])
    )
    L.append("- messages: %d | parts: %d" % (len(msgs), n_parts))
    L.append(
        "- tokens: in=%s out=%s reasoning=%s"
        % (sess["tokens_input"], sess["tokens_output"], sess["tokens_reasoning"])
    )
    L.append("- full-fidelity raw (incl. every tool call + reasoning): `../raw/%02d-%s.jsonl`" % (nn, sid))
    L.append("")
    L.append("## Task / prompt (first user message)")
    L.append("")
    for m in msgs:
        if m["type"] == "user":
            t = user_text(m["data"])
            if t:
                L.append(t)
                L.append("")
            break
    L.append("## Narrative (every text part, in order; reasoning traces live in the raw file)")
    L.append("")
    for m in msgs:
        if m["type"] != "assistant":
            continue
        texts = []
        for p in by_msg.get(m["id"], []):
            if p["type"] == "text":
                t = part_text(p["data"])
                if t:
                    texts.append(t)
        if texts:
            L.append("### [seq %s - %s]" % (m["seq"], iso(m["time_created"])))
            L.append("")
            for t in texts:
                L.append(t)
                L.append("")
    toolish = [
        (m["seq"], p)
        for m in msgs
        for p in by_msg.get(m["id"], [])
        if p["type"] not in ("text", "reasoning")
    ]
    if toolish:
        L.append("## Tool activity (compact; full payloads in the raw file)")
        L.append("")
        for seq, p in toolish[:500]:
            prev = (p["data"] or "")[:110].replace("\n", " ")
            L.append("- [seq %s] %s call=%s: %s" % (seq, p["type"], p["call_id"], prev))
        L.append("")
    with open(md_path, "w", encoding="utf-8") as f:
        f.write("\n".join(L))
    return {
        "nn": nn,
        "gen": gen,
        "id": sid,
        "agent": sess["agent"],
        "title": sess["title"],
        "msgs": len(msgs),
        "parts": n_parts,
        "created": iso(sess["time_created"]),
        "last": iso(sess["time_idle"] or sess["time_updated"]),
        "tokens_out": sess["tokens_output"],
        "md": md_path,
        "raw": raw_path,
    }


roster = [dump(main, 0, 0, True)]
nn = 1
for gen, row in tree:
    roster.append(dump(row, nn, gen, False))
    nn += 1

total_sessions = con.execute("SELECT COUNT(*) FROM session_v2").fetchone()[0]

idx = []
idx.append("# Ergo session archive")
idx.append("")
idx.append("- extracted: %s (point-in-time snapshot; the live store was never written to)" % EXTRACTED_AT)
idx.append("- main session: `%s` (%s), created %s, %d messages" % (main["id"], main["title"], iso(main["time_created"]), roster[0]["msgs"]))
idx.append("- descendant sessions captured: %d (of %d sessions total on this machine)" % (len(roster) - 1, total_sessions))
idx.append("- if the Ergo chat is still running, re-run the extractor to capture newer output")
idx.append("")
idx.append("| # | gen | session | agent | title | msgs | parts | tok out | created | last activity | report |")
idx.append("|---|-----|---------|-------|-------|------|-------|---------|---------|---------------|--------|")
for r in roster:
    idx.append(
        "| %02d | %s | `%s` | %s | %s | %d | %d | %s | %s | %s | `reports/%s` |"
        % (
            r["nn"],
            r["gen"],
            r["id"],
            r["agent"],
            (r["title"] or "").replace("|", "/"),
            r["msgs"],
            r["parts"],
            r["tokens_out"],
            r["created"],
            r["last"],
            os.path.basename(r["md"]),
        )
    )
idx.append("")
idx.append("## Layout")
idx.append("")
idx.append("- `reports/NN-*.md` - per session: task prompt + every assistant text part + compact tool log")
idx.append("- `raw/NN-*.jsonl` - full fidelity: every message, part, tool call payload, reasoning trace")
idx.append("- `COMPILATION.md` - the consolidated information record built from these transcripts")
idx.append("")
with open(os.path.join(ARCH, "INDEX.md"), "w", encoding="utf-8") as f:
    f.write("\n".join(idx))

print("=== extracted %d sessions (main + %d descendants) ===" % (len(roster), len(roster) - 1))
for r in roster:
    size_md = os.path.getsize(r["md"])
    size_raw = os.path.getsize(r["raw"])
    print(
        "%02d gen%d %-9s msgs=%-3d parts=%-4d md=%-7d raw=%-8d %s | %s"
        % (r["nn"], r["gen"], r["agent"], r["msgs"], r["parts"], size_md, size_raw, ascii_safe(r["title"])[:40], r["id"])
    )
print("archive at: %s" % ARCH)

con.close()
for f in ("opencode.db", "opencode.db-wal"):
    p = os.path.join(TMP, f)
    if os.path.exists(p):
        os.remove(p)
print("temp db copies removed")
