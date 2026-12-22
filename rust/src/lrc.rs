//! Тексты песен: LRCLIB (без ключей), разбор «[мм:сс] строка», время слов, запас на диске lyrics_cache.json.
use crate::net;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;
const API: &str = "https://lrclib.net/api/";
type Mark = (f64, u32, u32); // время, где слово (utf-16)
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Lyrics { pub synced: Vec<(f64, String)>, pub plain: Vec<String>, pub instrumental: bool, pub words: Vec<Option<Vec<Mark>>> }
impl Lyrics {
    pub fn empty(&self) -> bool { self.synced.is_empty() && self.plain.is_empty() && !self.instrumental }
    pub fn lines(&self) -> Vec<&str> { if self.synced.is_empty() { self.plain.iter().map(|s| s.as_str()).collect() } else { self.synced.iter().map(|s| s.1.as_str()).collect() } }
    fn json(&self) -> Value {
        let mut v = json!({"synced": self.synced, "plain": self.plain, "instrumental": self.instrumental});
        if self.words.iter().any(|w| w.is_some()) { v["words"] = json!(self.words); }
        v
    }
    fn from(v: &Value) -> Lyrics {
        let synced: Vec<_> = v["synced"].as_array().map(|a| a.iter().filter_map(|x| Some((x[0].as_f64()?, x[1].as_str()?.to_string()))).collect()).unwrap_or_default();
        Lyrics { synced, plain: v["plain"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(), instrumental: v["instrumental"] == true,
            words: v["words"].as_array().map(|a| a.iter().map(|w| w.as_array().map(|w| w.iter().filter_map(|m| Some((m[0].as_f64()?, m[1].as_u64()? as u32, m[2].as_u64()? as u32))).collect())).collect()).unwrap_or_default() }
    }
}
fn u16s(s: &str) -> u32 { s.encode_utf16().count() as u32 }
/// Метки времени open…close в строке -> (секунды, где начинается, где кончается).
fn stamps(s: &str, open: char, close: char) -> Vec<(f64, usize, usize)> {
    let mut v = vec![];
    let mut i = 0;
    while let Some(a) = s[i..].find(open).map(|a| a + i) {
        let Some(b) = s[a..].find(close).map(|b| b + a) else { break };
        let t = (|| { let (m, q) = s[a + 1..b].split_once(':')?; let ok = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit() || c == b'.'); (ok(m) && ok(q) && q.as_bytes()[0] != b'.').then_some(())?; Some(m.parse::<u32>().ok()? as f64 * 60.0 + q.parse::<f64>().ok()?) })();
        match t { Some(t) => { v.push((t, a, b + 1)); i = b + 1; } None => i = a + 1 }
    }
    v
}
fn split_words(raw: &str) -> (String, Option<Vec<Mark>>) {
    let st = stamps(raw, '<', '>');
    if st.is_empty() { return (raw.trim().into(), None); }
    let (mut clean, mut at) = (raw[..st[0].1].to_string(), vec![]);
    for (i, s) in st.iter().enumerate() { at.push((s.0, clean.len())); clean += &raw[s.2..st.get(i + 1).map_or(raw.len(), |n| n.1)]; }
    let lead = clean.len() - clean.trim_start().len();
    let text = clean.trim().to_string();
    let pos: Vec<usize> = at.iter().map(|a| a.1.saturating_sub(lead).min(text.len())).collect();
    let v = at.iter().enumerate().map(|(i, a)| {
        let (c0, c1) = (pos[i], *pos.get(i + 1).unwrap_or(&text.len()));
        (a.0, u16s(&text[..c0]), u16s(&text[..c0 + text[c0..c1.max(c0)].trim_end().len()]))
    }).collect();
    (text, Some(v))
}
fn parse(text: &str) -> (Vec<(f64, String)>, Vec<Option<Vec<Mark>>>) {
    let mut out = vec![];
    for line in text.lines() {
        let st = stamps(line, '[', ']');
        let (mut rest, mut i) = (String::new(), 0);
        for s in &st { rest += &line[i..s.1]; i = s.2; }
        rest += &line[i..];
        let (w, m) = split_words(&rest);
        for s in &st { out.push((s.0, w.clone(), m.clone())); }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(t, w, m)| ((t, w), m)).unzip()
}
fn pack(d: &Value) -> Lyrics {
    let (synced, words) = parse(d["syncedLyrics"].as_str().unwrap_or(""));
    Lyrics { synced, plain: d["plainLyrics"].as_str().unwrap_or("").lines().map(|l| l.trim().into()).collect(), instrumental: d["instrumental"] == true, words: if words.iter().any(|w| w.is_some()) { words } else { vec![] } }
}
fn get(path: &str, q: &[(&str, &str)]) -> Result<Value, String> {
    for i in 0..5 { // LRCLIB иногда отвечает 503 или молчит
        match net::request("GET", &format!("{API}{path}?{}", net::query(q)), &[], None, 6) {
            Ok((404, _)) => return Ok(Value::Null),
            Ok((200, b)) => if let Ok(v) = serde_json::from_slice(&b) { return Ok(v); },
            _ => {}
        }
        std::thread::sleep(std::time::Duration::from_secs(1 + i));
    }
    Err("нет связи с LRCLIB".into())
}
fn has(v: &Value, k: &str) -> bool { v[k].as_str().is_some_and(|s| !s.is_empty()) }
fn words(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }
/// Убрать «(Official Video)», «[Lyrics]» и всё после «|», «/», «feat.», «клип»…
fn clean(t: &str) -> String {
    let (mut s, c): (String, Vec<char>) = (String::new(), t.chars().collect());
    let mut i = 0;
    while i < c.len() {
        if "([【「".contains(c[i]) { if let Some(n) = c[i + 1..].iter().position(|x| ")]】」".contains(*x)) { while s.ends_with(char::is_whitespace) { s.pop(); } i += n + 2; continue; } }
        s.push(c[i]);
        i += 1;
    }
    let c: Vec<char> = s.chars().collect();
    for i in 0..c.len() {
        if c[i] == '|' || c[i] == '/' { return c[..i].iter().collect::<String>().trim_end().into(); }
        if i > 0 && c[i - 1].is_whitespace() && !c[i].is_whitespace() {
            let rest: String = c[i..].iter().collect::<String>().to_lowercase();
            if ["official", "lyric video", "lyrics", "lyric", "music video", "mv", "клип", "кавер", "cover", "prod", "ft", "feat"].iter().any(|w| rest.strip_prefix(w).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_'))) { return c[..i].iter().collect::<String>().trim_end().into(); }
        }
    }
    s
}
fn variants(artist: &str, title: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let t = clean(title);
    let mut add = |a: &str, t: &str| { let (a, t) = (words(a), words(t).trim_matches([' ', '-', '–', '—', '_', '.', ',']).to_string()); if !t.is_empty() && (a.as_str(), t.as_str()) != (artist, title) && !out.contains(&(a.clone(), t.clone())) { out.push((a, t)); } };
    add(artist, &t);
    if let Some(d) = [" - ", " – ", " — "].iter().filter_map(|d| t.find(d).map(|i| (i, d.len()))).min() { add(&t[..d.0], &t[d.0 + d.1..]); }
    out
}
fn one(artist: &str, title: &str, dur: f64) -> Result<Option<Lyrics>, String> {
    let sec = (dur.round() as i64).to_string();
    let mut q = vec![("artist_name", artist), ("track_name", title)];
    if dur > 0.0 { q.push(("duration", &sec)); }
    let d = get("get", &q)?;
    if has(&d, "syncedLyrics") || has(&d, "plainLyrics") || d["instrumental"] == true { return Ok(Some(pack(&d))); }
    // точного совпадения нет — поиск, ближайшее по длительности
    let all: Vec<Value> = get("search", &[("track_name", title), ("artist_name", artist)])?.as_array().cloned().unwrap_or_default().into_iter().filter(|f| has(f, "syncedLyrics") || has(f, "plainLyrics")).collect();
    let far = |f: &Value| (f["duration"].as_f64().unwrap_or(0.0) - dur).abs();
    let mut found = all.clone();
    if dur > 0.0 {
        found.retain(|f| f["duration"].as_f64().unwrap_or(dur) - dur < 12.0 && dur - f["duration"].as_f64().unwrap_or(dur) < 12.0);
        // другая версия песни: синхронный текст разъедется, а обычный подойдёт и так
        if found.is_empty() { found = all.into_iter().filter(|f| has(f, "plainLyrics")).map(|mut f| { f["syncedLyrics"] = Value::Null; f }).collect(); }
    }
    found.sort_by(|a, b| (!has(a, "syncedLyrics")).cmp(&!has(b, "syncedLyrics")).then(far(a).total_cmp(&far(b))));
    Ok(found.first().or(d.is_object().then_some(&d)).map(pack))
}
fn fetch(artist: &str, title: &str, dur: f64) -> Result<Option<Lyrics>, String> {
    if let Some(l) = one(artist, title, dur)? { return Ok(Some(l)); }
    for (a, t) in variants(artist, title) { if let Some(l) = one(&a, &t, dur)? { return Ok(Some(l)); } }
    if title.contains('*') && dur > 0.0 { // «инц*ста»: свободный поиск без слова со звёздочкой, длительность обязана сойтись
        let q = clean(title).split_whitespace().filter(|w| !w.contains('*')).map(String::from).collect::<Vec<_>>();
        if !q.is_empty() {
            let far = |f: &Value| (f["duration"].as_f64().unwrap_or(0.0) - dur).abs();
            let mut v: Vec<Value> = get("search", &[("q", format!("{} {artist}", q.join(" ")).trim())])?.as_array().cloned().unwrap_or_default().into_iter().filter(|f| (has(f, "syncedLyrics") || has(f, "plainLyrics")) && far(f) < 4.0).collect();
            v.sort_by(|a, b| (!has(a, "syncedLyrics")).cmp(&!has(b, "syncedLyrics")).then(far(a).total_cmp(&far(b))));
            return Ok(v.first().map(pack));
        }
    }
    Ok(None)
}
static CACHE: Mutex<Option<Map<String, Value>>> = Mutex::new(None);
/// Текст песни: из запаса или из сети. Ok(None) — не нашлось.
pub fn find(root: &PathBuf, write: bool, artist: &str, title: &str, dur: f64) -> Result<Option<Lyrics>, String> {
    let (path, key) = (root.join("lyrics_cache.json"), format!("{artist} — {title}").to_lowercase());
    {
        let mut c = CACHE.lock().unwrap();
        let m = c.get_or_insert_with(|| std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()).unwrap_or_default());
        // «не нашлось» до очистки названий с YouTube (v < 2) — поискать ещё раз
        if let Some(v) = m.get(&key).filter(|v| v["none"] != true || v["v"].as_i64().unwrap_or(1) >= 2) { let l = Lyrics::from(v); return Ok((!l.empty()).then_some(l)); }
    }
    let l = fetch(artist, title, dur)?;
    let mut c = CACHE.lock().unwrap();
    let m = c.as_mut().unwrap();
    m.shift_remove(&key);
    m.insert(key, l.as_ref().map_or_else(|| json!({"synced": [], "plain": [], "instrumental": false, "none": true, "v": 2}), |l| l.json()));
    while m.len() > 300 { let k = m.keys().next().unwrap().clone(); m.shift_remove(&k); }
    if write { let t = path.with_extension("tmp_rs"); if std::fs::write(&t, serde_json::to_string(m).unwrap()).is_ok() { let _ = std::fs::rename(&t, &path); } }
    Ok(l.filter(|l| !l.empty()))
}
fn cjk(c: char) -> bool { matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}') }
/// Время слов строки: (начало, конец, c0, c1).
pub fn times(l: &Lyrics, i: usize) -> Vec<(f64, f64, u32, u32)> {
    let (t0, text) = &l.synced[i];
    let t1 = l.synced.get(i + 1).map_or(t0 + 4.0, |n| n.0);
    if let Some(Some(m)) = l.words.get(i) {
        return m.iter().enumerate().filter(|(_, w)| w.2 > w.1).map(|(j, w)| (w.0, m.get(j + 1).map_or(t1.min(w.0 + 1.5), |n| n.0).max(w.0), w.1, w.2)).collect();
    }
    // меток нет: делим по слогам; после строки бывает проигрыш, поэтому слогу не больше 0.62 с
    let mut v: Vec<(u32, u32, f64)> = vec![];
    let (mut at, mut open, mut vowel) = (0u32, false, false);
    for c in text.chars() {
        let n = c.len_utf16() as u32;
        if c.is_whitespace() { open = false; }
        else {
            if !open || cjk(c) { v.push((at, at, 0.0)); vowel = false; }
            let w = v.last_mut().unwrap();
            w.1 = at + n;
            let is = c.to_lowercase().next().is_some_and(|c| "aeiouyäöüáéíóúàèìòùâêîôûãõåæœøаеёиоуыэюяіїє".contains(c));
            if is && !vowel { w.2 += 1.0; }
            vowel = is;
            open = !cjk(c);
        }
        at += n;
    }
    let total: f64 = v.iter().map(|w| w.2.max(1.0) + 0.3).sum();
    let span = ((t1 - t0) * 0.92).min(total * 0.62);
    let mut s = *t0;
    v.iter().map(|w| { let e = s + span * (w.2.max(1.0) + 0.3) / total; let q = (s, e, w.0, w.1); s = e; q }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn like_python() { // ожидания сняты с widgets/lyrics.py
        let (s, w) = parse("[00:10.00][00:20.5] Hello world\n[00:01.2]<00:01.20>Раз <00:01.80>два<00:02.40>\n[ar: кто-то]");
        assert_eq!(s, vec![(1.2, "Раз два".to_string()), (10.0, "Hello world".into()), (20.5, "Hello world".into())]);
        assert_eq!(w, vec![Some(vec![(1.2, 0, 3), (1.8, 4, 7), (2.4, 7, 7)]), None, None]);
        let l = Lyrics { synced: s, words: w, ..Default::default() };
        let t = times(&l, 1);
        assert_eq!((t[0].2, t[0].3, t[1].2, t[1].3), (0, 5, 6, 11));
        assert!((t[0].1 - (10.0 + 3.6 * 0.62 * 2.3 / 3.6)).abs() < 1e-9 && (t[1].1 - 12.232).abs() < 1e-9, "{t:?}");
        assert_eq!(clean("Песня (Official Video) [HD] feat. Кто"), "Песня");
        assert_eq!(clean("Coverage | Live"), "Coverage");
        assert_eq!(variants("Канал", "Группа - Песня (клип)"), vec![("Канал".into(), "Группа - Песня".into()), ("Группа".to_string(), "Песня".to_string())]);
    }
}
