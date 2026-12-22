//! Spotify Web API для сердечка и «Дальше»: вход один раз в браузере (OAuth PKCE), пароль видит только Spotify.
//! Ключи — в config.json, раздел «spotify»: он общий с версией на Python (Spotify при обновлении меняет ключ,
//! и держать его в двух местах нельзя — второе перестало бы работать).
use crate::config::Words;
use crate::net;
use crate::time::unix;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{atomic::{AtomicU32, Ordering::SeqCst}, Arc, Mutex};
use std::time::{Duration, Instant};
const PORT: u16 = 8765;
pub const REDIRECT: &str = "http://127.0.0.1:8765/callback";
const SCOPES: &str = "user-library-read user-library-modify user-read-currently-playing user-read-playback-state";
static LOCK: Mutex<()> = Mutex::new(());
static TOKEN: Mutex<()> = Mutex::new(());
static TURN: AtomicU32 = AtomicU32::new(0); // новый вход отменяет прошлый, который ещё ждёт браузера
type Res<T> = Result<T, String>;
#[derive(Clone)]
pub struct Spotify { pub path: PathBuf, pub w: Arc<Words> }
impl Spotify {
    fn all(&self) -> Option<Value> { serde_json::from_str(std::fs::read_to_string(&self.path).ok()?.trim_start_matches('\u{feff}')).ok() }
    fn cfg(&self) -> Value { let _g = LOCK.lock().unwrap(); self.all().map(|v| v["spotify"].clone()).unwrap_or(Value::Null) }
    /// Поменять только свой раздел; файл не прочитался — не трогать его вовсе.
    pub fn store(&self, set: &[(&str, Value)]) {
        let _g = LOCK.lock().unwrap();
        let Some(mut v) = self.all().filter(|v| v.is_object()).or_else(|| (!self.path.exists()).then(|| json!({}))) else { return };
        if !v["spotify"].is_object() { v["spotify"] = json!({}); }
        let s = v["spotify"].as_object_mut().unwrap();
        for (k, x) in set { if x.is_null() { s.remove(*k); } else { s.insert((*k).into(), x.clone()); } }
        let tmp = self.path.with_extension("tmp_rs");
        if std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap()).is_ok() { let _ = std::fs::rename(&tmp, &self.path); }
    }
    pub fn client(&self) -> String { self.cfg()["client_id"].as_str().unwrap_or("").into() }
    pub fn logged(&self) -> bool { self.cfg()["refresh_token"].as_str().is_some_and(|s| !s.is_empty()) }
    pub fn logout(&self) { self.store(&[("refresh_token", Value::Null), ("access_token", Value::Null), ("expires", Value::Null)]); }
    fn ask_token(&self, q: &[(&str, &str)]) -> Res<()> {
        let (code, b) = net::request("POST", "https://accounts.spotify.com/api/token", &[("Content-Type", "application/x-www-form-urlencoded")], Some(net::query(q).as_bytes()), 15).map_err(|e| self.w.trf("нет связи со Spotify ({})", &[&e]))?;
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        let Some(t) = v["access_token"].as_str().filter(|_| code == 200) else { return Err(self.w.trf("Spotify не дал ключ ({})", &[&code.to_string()])) };
        let mut s = vec![("access_token", json!(t)), ("expires", json!(unix() + v["expires_in"].as_f64().unwrap_or(3600.0) - 60.0))];
        for k in ["refresh_token", "scope"] { if v[k].is_string() { s.push((k, v[k].clone())); } }
        self.store(&s);
        Ok(())
    }
    fn token(&self) -> Res<String> {
        let _g = TOKEN.lock().unwrap();
        for _ in 0..2 {
            let c = self.cfg();
            let Some(r) = c["refresh_token"].as_str() else { return Err(self.w.tr("не выполнен вход")) };
            if let Some(t) = c["access_token"].as_str().filter(|_| unix() < c["expires"].as_f64().unwrap_or(0.0)) { return Ok(t.into()); }
            self.ask_token(&[("grant_type", "refresh_token"), ("refresh_token", r), ("client_id", c["client_id"].as_str().unwrap_or(""))])?;
        }
        Err(self.w.tr("не выполнен вход"))
    }
    fn call(&self, method: &str, path: &str) -> Res<Value> {
        for again in [true, false] {
            let auth = format!("Bearer {}", self.token()?);
            let (code, b) = net::request(method, &format!("https://api.spotify.com/v1{path}"), &[("Authorization", &auth)], None, 10).map_err(|e| self.w.trf("нет связи со Spotify ({})", &[&e]))?;
            if code == 401 && again { self.store(&[("expires", json!(0))]); continue; } // ключ устарел раньше срока
            if code / 100 != 2 { return Err(self.w.trf("Spotify ответил {}", &[&code.to_string()])); }
            return Ok(serde_json::from_slice(&b).unwrap_or(Value::Null));
        }
        Err(self.w.trf("Spotify ответил {}", &["401"]))
    }
    /// Что играет: (id, название).
    pub fn current(&self) -> Res<Option<(String, String)>> {
        let v = self.call("GET", "/me/player/currently-playing")?;
        let i = &v["item"];
        Ok(if i["type"] == "track" { i["id"].as_str().map(|s| (s.into(), i["name"].as_str().unwrap_or("").into())) } else { None })
    }
    /// С февраля 2026 лайки живут в /me/library; у старых приложений ещё может работать только прежний адрес.
    fn library(&self, method: &str, tail: &str, id: &str) -> Res<Value> {
        self.call(method, &format!("/me/library{tail}?uris=spotify%3Atrack%3A{id}")).or_else(|e| self.call(method, &format!("/me/tracks{tail}?ids={id}")).map_err(|_| e))
    }
    pub fn liked(&self, id: &str) -> Res<bool> { Ok(self.library("GET", "/contains", id)?[0].as_bool().unwrap_or(false)) }
    pub fn set_liked(&self, id: &str, on: bool) -> Res<()> { self.library(if on { "PUT" } else { "DELETE" }, "", id).map(|_| ()) }
    /// Знает ли Spotify такое приложение: на заведомо пустой вход чужому ключу он отвечает invalid_client.
    fn known(&self, client: &str) -> bool {
        let q = net::query(&[("grant_type", "authorization_code"), ("code", "x"), ("redirect_uri", REDIRECT), ("client_id", client), ("code_verifier", &"a".repeat(50))]);
        let r = net::request("POST", "https://accounts.spotify.com/api/token", &[("Content-Type", "application/x-www-form-urlencoded")], Some(q.as_bytes()), 10);
        !r.is_ok_and(|(_, b)| serde_json::from_slice::<Value>(&b).is_ok_and(|v| v["error"] == "invalid_client"))
    }
    pub fn can_queue(&self) -> bool { let c = self.cfg(); c["refresh_token"].is_string() && c["scope"].as_str().is_none_or(|s| s.contains("user-read-playback-state")) }
    /// Следующий в очереди: (название, исполнители).
    pub fn up_next(&self) -> Res<Option<(String, String)>> {
        let v = self.call("GET", "/me/player/queue")?;
        let i = &v["queue"][0];
        let Some(n) = i["name"].as_str() else { return Ok(None) };
        let who = i["artists"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", ")).filter(|s| !s.is_empty()).or(i["show"]["name"].as_str().map(String::from)).unwrap_or_default();
        Ok(Some((n.into(), who)))
    }
    /// Открыть вход Spotify в браузере и дождаться разрешения (до трёх минут) — звать в фоне.
    pub fn login(&self) -> Res<()> {
        use std::io::{Read, Write};
        let turn = TURN.fetch_add(1, SeqCst) + 1;
        let client = self.client();
        if !self.known(&client) { return Err(self.w.tr("Spotify не знает такого Client ID. Проверь, что скопирован именно Client ID, а не Client Secret: они похожи.")); }
        let verifier = crate::crypt::b64url(&crate::crypt::random(72));
        let state = crate::crypt::b64url(&crate::crypt::random(16));
        let mut l = std::net::TcpListener::bind(("127.0.0.1", PORT));
        for _ in 0..10 { if l.is_ok() { break; } std::thread::sleep(Duration::from_millis(100)); l = std::net::TcpListener::bind(("127.0.0.1", PORT)); } // прошлый вход ещё отпускает порт
        let l = l.map_err(|e| e.to_string())?;
        let _ = l.set_nonblocking(true);
        crate::win::open(&format!("https://accounts.spotify.com/authorize?{}", net::query(&[("client_id", &client), ("response_type", "code"), ("redirect_uri", REDIRECT), ("code_challenge_method", "S256"),
            ("code_challenge", &crate::crypt::b64url(&crate::crypt::sha256(verifier.as_bytes()))), ("scope", SCOPES), ("state", &state)])));
        let end = Instant::now() + Duration::from_secs(180);
        let mut code = Err(self.w.tr("вход не завершён"));
        while Instant::now() < end && TURN.load(SeqCst) == turn {
            let Ok((mut c, _)) = l.accept() else { std::thread::sleep(Duration::from_millis(100)); continue };
            let _ = (c.set_nonblocking(false), c.set_read_timeout(Some(Duration::from_secs(2))));
            let mut b = [0u8; 8192];
            let n = c.read(&mut b).unwrap_or(0);
            let line = String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or("").to_string();
            let get = |k: &str| line.split([' ', '?', '&']).find_map(|x| x.strip_prefix(&format!("{k}=")).map(String::from));
            let mine = get("state").is_some_and(|s| s == state);
            let ok = mine && get("code").is_some();
            let text = self.w.tr(if ok { "<h2>Готово — можно закрыть вкладку.</h2>" } else { "<h2>Вход не удался — попробуй ещё раз из виджета.</h2>" });
            let body = format!("<meta charset='utf-8'><body style='font-family:Segoe UI;background:#121318;color:#eee;text-align:center;padding-top:80px'>{text}");
            let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
            if ok { code = Ok(get("code").unwrap()); break; }
            if let Some(e) = get("error").filter(|_| mine) { code = Err(e); break; }
        }
        self.ask_token(&[("grant_type", "authorization_code"), ("code", &code?), ("redirect_uri", REDIRECT), ("client_id", &client), ("code_verifier", &verifier)])
    }
}
