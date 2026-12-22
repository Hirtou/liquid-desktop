//! AI-помощники (Claude Code, Codex, Antigravity): подключение хуков и сам хук — `liquid-desktop.exe --hook <кто> <событие>`.
//! Наружу уходит только «что делает»: ни текста разговора, ни содержимого файлов.
use crate::config::{Store, Words};
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ORDER: [(&str, &str); 3] = [("claude", "Claude Code"), ("codex", "Codex"), ("antigravity", "Antigravity")];
const NAME: &str = "liquid-desktop";
type Events = &'static [(&'static str, &'static str, bool)]; // событие, наше имя, нужен ли matcher
fn agent(a: &str) -> (PathBuf, PathBuf, Events) {
    let h = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default());
    match a {
        "claude" => (h.join(".claude"), h.join(".claude/settings.json"), &[("UserPromptSubmit", "prompt", false), ("PreToolUse", "pre", true), ("PostToolUse", "post", true), ("Notification", "notify", false), ("Stop", "stop", false)]),
        "codex" => (h.join(".codex"), h.join(".codex/hooks.json"), &[("UserPromptSubmit", "prompt", false), ("PreToolUse", "pre", false), ("PostToolUse", "post", false), ("PermissionRequest", "notify", false), ("Stop", "stop", false)]),
        _ => (h.join(".gemini"), h.join(".gemini/config/hooks.json"), &[("PreInvocation", "invoke", false), ("PreToolUse", "pre", true), ("PostToolUse", "post", true), ("Stop", "stop", false)]),
    }
}
/// Наш ли это хук — этой программы или версии на Python.
fn ours(e: &Value) -> bool {
    let cmd = |v: &Value| { let c = v["command"].as_str().unwrap_or("").replace('\\', "/").to_lowercase(); c.contains("claude_hook.py") || c.contains("agent_hook.py") || (c.contains("liquid-desktop") && c.contains("--hook")) };
    cmd(e) || e["hooks"].as_array().is_some_and(|h| h.iter().any(cmd))
}
fn read(p: &Path) -> Result<Map<String, Value>, String> {
    if !p.is_file() { return Ok(Map::new()); }
    let s = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
    match serde_json::from_str(s.trim_start_matches('\u{feff}')) { Ok(Value::Object(m)) => Ok(m), _ => Err("не читается".into()) }
}
fn write(p: &Path, m: &Map<String, Value>) -> Result<(), String> {
    if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    let tmp = p.with_extension("liquid.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(m).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| e.to_string())
}
pub fn installed(a: &str) -> bool { agent(a).0.is_dir() }
pub fn connected(a: &str) -> bool {
    let (_, p, ev) = agent(a);
    let Ok(m) = read(&p) else { return false };
    let Some(b) = m.get(if a == "antigravity" { NAME } else { "hooks" }) else { return false };
    ev.iter().all(|e| b[e.0].as_array().is_some_and(|v| v.iter().any(ours)))
}
/// Чужая программа в этой же папке (версия на Python) уже подключала помощника: её хук больше не запустится.
fn here(a: &str, old: bool) -> bool {
    let home = crate::autostart::home().replace('\\', "/");
    fn any(v: &Value, f: &dyn Fn(&str) -> bool) -> bool { match v { Value::String(s) => f(s), Value::Array(a) => a.iter().any(|v| any(v, f)), Value::Object(m) => m.values().any(|v| any(v, f)), _ => false } }
    read(&agent(a).1).is_ok_and(|m| any(&Value::Object(m), &|s| { let s = s.replace('\\', "/").to_lowercase(); s.contains(&home) && (s.contains("_hook.py") || (!old && s.contains("--hook"))) }))
}
/// После обновления с версии на Python: переписать её хуки на эту программу.
pub fn adopt() { for (a, _) in ORDER { if here(a, true) { if let Err(e) = connect(a) { crate::log::line(&format!("помощник {a}: хук не переписан ({e})")); } } } }
/// Программу удаляют: убрать хуки, ведущие в эту папку.
pub fn cleanup() { for (a, _) in ORDER { if here(a, false) { let _ = disconnect(a); } } }
pub fn connect(a: &str) -> Result<(), String> {
    let (_, p, ev) = agent(a);
    let mut m = read(&p)?;
    if p.is_file() { let n = crate::widgets::now(); let to = format!("{}.before-liquid-{:04}{:02}{:02}-{:02}{:02}{:02}", p.display(), n.year, n.month, n.day, n.h, n.m, n.s); std::fs::copy(&p, to).map_err(|e| e.to_string())?; }
    let b = m.entry(if a == "antigravity" { NAME } else { "hooks" }).or_insert_with(|| json!({})).as_object_mut().ok_or("не читается")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    for (e, arg, matcher) in ev {
        let mut v: Vec<Value> = b.get(*e).and_then(|v| v.as_array()).cloned().unwrap_or_default();
        v.retain(|x| !ours(x));
        let h = json!({ "type": "command", "command": format!("\"{exe}\" --hook {a} {arg}") });
        v.push(if a == "antigravity" && !matcher { h } else if *matcher { json!({ "matcher": "*", "hooks": [h] }) } else { json!({ "hooks": [h] }) });
        b.insert((*e).into(), Value::Array(v));
    }
    if a == "antigravity" { b.insert("enabled".into(), true.into()); }
    write(&p, &m)
}
pub fn disconnect(a: &str) -> Result<(), String> {
    let (_, p, _) = agent(a);
    if !p.is_file() { return Ok(()); }
    let mut m = read(&p)?;
    let key = if a == "antigravity" { NAME } else { "hooks" };
    let Some(b) = m.get_mut(key).and_then(|b| b.as_object_mut()) else { return Ok(()) };
    let mut changed = false;
    for k in b.keys().cloned().collect::<Vec<_>>() {
        let Some(v) = b[&k].as_array_mut() else { continue };
        let n = v.len();
        v.retain(|x| !ours(x));
        if v.len() != n { changed = true; if v.is_empty() { b.shift_remove(&k); } }
    }
    if !changed { return Ok(()); }
    if !b.values().any(|v| v.is_array()) { m.shift_remove(key); }
    write(&p, &m)
}

// ---------- сам хук ----------
fn short(p: &str) -> String { let p = p.trim_end_matches(['\\', '/']); p.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(p).into() }
fn clip(s: &str, n: usize) -> String { let s = s.split_whitespace().collect::<Vec<_>>().join(" "); if s.chars().count() > n { s.chars().take(n).collect::<String>() + "…" } else { s } }
fn s<'a>(v: &'a Value, k: &[&str]) -> &'a str { k.iter().find_map(|k| v[*k].as_str().filter(|s| !s.is_empty())).unwrap_or("") }
fn describe(w: &Words, a: &str, tool: &str, i: &Value) -> (&'static str, String) {
    let t = |x: &str| w.tr(x);
    let find = |q: &str| t("Ищу «%s»").replace("%s", q);
    match a {
        "claude" => match tool {
            "Read" => ("read", t("Читаю ") + &short(s(i, &["file_path", "path", "pattern"]))),
            "Grep" | "Glob" | "NotebookRead" | "LS" => ("read", find(&s(i, &["file_path", "path", "pattern"]).chars().take(28).collect::<String>())),
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => ("edit", t("Правлю ") + &short(s(i, &["file_path", "notebook_path"]))),
            "Bash" | "PowerShell" | "BashOutput" | "KillShell" | "TaskStop" | "Monitor" => { let x = s(i, &["description", "command"]); ("run", if x.is_empty() { t("Запускаю команду") } else { clip(x, 40) }) }
            "WebFetch" | "WebSearch" => ("web", t("Ищу в интернете")),
            "Agent" | "Task" => ("think", t("Зову помощника")),
            "AskUserQuestion" => ("ask", t("Спрашиваю тебя")),
            _ => ("think", t("Думаю…")),
        },
        "codex" => match tool {
            "Bash" => { let x = match &i["command"] { Value::Array(v) => v.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "), v => v.as_str().unwrap_or("").into() }; ("run", if x.is_empty() { t("Запускаю команду") } else { clip(&x, 40) }) }
            "apply_patch" | "Edit" | "Write" => {
                let x = s(i, &["command", "patch", "input"]);
                let f = x.lines().find_map(|l| { let i = l.find("*** ")?; ["Update File: ", "Add File: ", "Delete File: "].iter().find_map(|k| l[i + 4..].strip_prefix(k)) });
                ("edit", f.map(|f| t("Правлю ") + &short(f.trim())).unwrap_or_else(|| t("Правлю…")))
            }
            "spawn_agent" | "Agent" => ("think", t("Зову помощника")),
            "update_plan" => ("think", t("Составляю план")),
            _ if tool.starts_with("mcp__") => ("think", t("Использую ") + tool.rsplit("__").next().unwrap_or("")),
            _ => ("think", t("Думаю…")),
        },
        _ => {
            let low: Map<String, Value> = i.as_object().map(|m| m.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect()).unwrap_or_default();
            let low = Value::Object(low);
            match tool {
                "view_file" | "list_dir" | "view_file_outline" | "view_code_item" => { let x = s(&low, &["absolutepath", "targetfile", "directorypath", "path", "file"]); ("read", if x.is_empty() { t("Читаю…") } else { t("Читаю ") + &short(x) }) }
                "find_by_name" | "grep_search" | "codebase_search" => { let x = s(&low, &["query", "pattern", "searchpattern", "name"]); ("read", if x.is_empty() { t("Читаю…") } else { find(&clip(x, 28)) }) }
                "write_to_file" | "replace_file_content" | "multi_replace_file_content" => { let x = s(&low, &["targetfile", "absolutepath", "path", "file"]); ("edit", if x.is_empty() { t("Правлю…") } else { t("Правлю ") + &short(x) }) }
                "run_command" => { let x = s(&low, &["commandline", "command"]); ("run", if x.is_empty() { t("Запускаю команду") } else { clip(x, 40) }) }
                "search_web" | "read_url_content" | "read_browser_page" => ("web", t("Ищу в интернете")),
                "invoke_subagent" | "define_subagent" | "manage_subagents" => ("think", t("Зову помощника")),
                "ask_question" | "ask_permission" => ("ask", t("Нужен твой ответ!")),
                _ if tool.starts_with("browser_") => ("web", t("Ищу в интернете")),
                _ => ("think", t("Думаю…")),
            }
        }
    }
}
fn truthy(v: &Value) -> bool { match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64() != Some(0.0), Value::String(s) => !s.is_empty(), Value::Array(a) => !a.is_empty(), Value::Object(o) => !o.is_empty() } }
fn failed(v: &Value, claude: bool) -> bool {
    match v {
        Value::Object(_) => truthy(&v["is_error"]) || truthy(&v["error"]) || truthy(&v["interrupted"]) || v.get("exit_code").or(v.get("returncode")).and_then(|c| c.as_i64()).is_some_and(|c| c != 0),
        Value::String(x) if claude => { let x = x.trim_start().to_lowercase(); x.starts_with("error") || x.starts_with("ошибка") }
        _ => false,
    }
}
/// Сколько памяти занял разговор: последняя запись usage в журнале Claude.
fn tokens(path: &str) -> Option<i64> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let n = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(n.saturating_sub(512 * 1024))).ok()?;
    let mut b = vec![];
    f.read_to_end(&mut b).ok()?;
    String::from_utf8_lossy(&b).lines().rev().filter(|l| l.contains("\"usage\"")).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        let u = &v["message"]["usage"];
        let t = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().map(|k| u[*k].as_i64().unwrap_or(0)).sum::<i64>();
        (t > 0).then_some(t)
    })
}
/// Замок рядом с файлом состояния: хуки часто приходят парами.
struct Lock(Option<std::fs::File>);
impl Lock {
    fn new(p: &Path) -> Lock {
        use std::os::windows::fs::OpenOptionsExt;
        let end = Instant::now() + Duration::from_secs(2);
        loop { // без общего доступа: второй ждёт первого
            match std::fs::OpenOptions::new().append(true).create(true).share_mode(0).open(p) { Ok(f) => return Lock(Some(f)), Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)), Err(_) => return Lock(None) }
        }
    }
}
pub fn hook(a: &str, event: &str) {
    if !ORDER.iter().any(|o| o.0 == a) { return; }
    let mut b = vec![];
    let _ = std::io::stdin().read_to_end(&mut b);
    let d: Value = serde_json::from_str(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}')).unwrap_or(json!({}));
    let quiet = a == "claude" && event == "notify" && (d["notification_type"] == "idle_prompt" || d["message"].as_str().unwrap_or("").to_lowercase().contains("waiting for your input"));
    if !quiet {
        let st = Store::load();
        let p = st.root.join(format!("{a}_status.json"));
        let lock = Lock::new(&st.root.join(format!("{a}_status.json.lock")));
        let mut m = read(&p).unwrap_or_default();
        if step(&st.words, a, event, &d, &mut m) {
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, Value::Object(m).to_string()).is_ok() { let _ = std::fs::rename(&tmp, &p); }
        }
        drop(lock.0);
    }
    let out = match (a, event) { ("antigravity", "pre" | "stop") => "{\"decision\": \"allow\"}", ("antigravity", _) | ("codex", "stop") => "{}", _ => "" };
    if !out.is_empty() { let _ = std::io::stdout().write_all(out.as_bytes()); }
}
fn step(w: &Words, a: &str, event: &str, d: &Value, m: &mut Map<String, Value>) -> bool {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let t = |x: &str| w.tr(x);
    let think = || ("think", t("Думаю…"));
    let n = crate::widgets::now();
    let today = format!("{:04}-{:02}-{:02}", n.year, n.month, n.day);
    let claude = a == "claude";
    let mut counts = m.get("counts").filter(|c| c["date"] == today.as_str()).cloned().unwrap_or_else(|| json!({ "date": today, "edit": 0, "run": 0, "read": 0, "web": 0 }));
    let (tool, input, bad) = if a == "antigravity" { (d["toolCall"]["name"].as_str().unwrap_or(""), &d["toolCall"]["args"], truthy(&d["error"])) } else { (d["tool_name"].as_str().unwrap_or(""), &d["tool_input"], failed(&d["tool_response"], claude)) };
    let mut event = event;
    if event == "invoke" {
        if d["invocationNum"] == 0 || d["invocationNum"] == "0" { event = "prompt"; }
        else if !matches!(m.get("state").and_then(|s| s.as_str()), Some("ask" | "oops")) { return false; }
    }
    let count = |m: &Map<String, Value>, k: &str| m.get(k).and_then(|v| v.as_i64()).unwrap_or(0);
    let (state, detail) = match event {
        "pre" => {
            let (s, x) = describe(w, a, tool, input);
            if claude {
                if let Some(c) = counts.get(s).and_then(|c| c.as_i64()) { counts[s] = (c + 1).into(); }
                if s == "edit" { m.insert("task_edits".into(), (count(m, "task_edits") + 1).into()); }
            }
            if s != "think" {
                let mut h = vec![json!({ "s": s, "d": x, "t": now })];
                h.extend(m.get("history").and_then(|h| h.as_array()).cloned().unwrap_or_default());
                h.truncate(6);
                m.insert("history".into(), h.into());
            }
            (s, x)
        }
        "post" if bad => { m.insert("fails".into(), (count(m, "fails") + 1).into()); m.insert("failed_at".into(), now.into()); ("oops", t("Ой, ошибка — разбираюсь")) }
        "post" => { m.insert("fails".into(), 0.into()); think() }
        "invoke" => think(),
        "prompt" => { m.insert("started".into(), now.into()); m.insert("finished".into(), Value::Null); m.insert("fails".into(), 0.into()); if claude { m.insert("task_edits".into(), 0.into()); } think() }
        "stop" => { m.insert("finished".into(), now.into()); if a == "antigravity" && d["terminationReason"] == "error" { ("oops", t("Ой, ошибка — разбираюсь")) } else { ("done", t("Готово!")) } }
        "notify" => ("ask", t("Нужен твой ответ!")),
        _ => return false,
    };
    if claude {
        if matches!(event, "post" | "stop") { if let Some(n) = d["transcript_path"].as_str().and_then(tokens) { m.insert("context".into(), json!({ "tokens": n, "time": now })); } }
        m.insert("counts".into(), counts);
    }
    for (k, v) in [("state", json!(state)), ("detail", json!(detail)), ("time", json!(now))] { m.insert(k.into(), v); }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps() {
        let w = Words { lang: "ru".into(), ..Default::default() };
        let mut m = Map::new();
        assert!(step(&w, "claude", "prompt", &json!({}), &mut m));
        assert!(step(&w, "claude", "pre", &json!({"tool_name": "Edit", "tool_input": {"file_path": "D:\\a\\b.rs"}}), &mut m));
        assert_eq!((m["state"].as_str(), m["detail"].as_str(), m["task_edits"].as_i64(), m["counts"]["edit"].as_i64()), (Some("edit"), Some("Правлю b.rs"), Some(1), Some(1)));
        step(&w, "claude", "post", &json!({"tool_response": {"exit_code": 1}}), &mut m);
        assert_eq!(m["state"], "oops");
        assert!(!step(&w, "antigravity", "invoke", &json!({"invocationNum": 3}), &mut Map::new()));
    }
}
