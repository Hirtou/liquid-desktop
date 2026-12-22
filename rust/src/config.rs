//! Настройки. Пока версия на Python главная, её config.json только читаем; всё, что меняет эта программа,
//! ложится рядом в свой state.json (по разделам) и накладывается сверху.
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

/// Слова, которых нет в общих lang_*.json: появились только здесь.
static EXTRA: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(|| serde_json::from_str(include_str!("../assets/extra.json")).unwrap_or_default());
fn extra(lang: &str, s: &str) -> Option<String> { EXTRA.get(s)?.get(match lang { "en" => 0, "uk" => 1, "es" => 2, _ => return None })?.as_str().map(String::from) }
static LANG: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Слово с языком программы — для окон, у которых настроек под рукой нет.
pub fn word(s: &str) -> String { extra(&LANG.lock().unwrap(), s).unwrap_or_else(|| s.into()) }
/// Переводы: отдельно от настроек — их берут с собой фоновые потоки.
#[derive(Default)]
pub struct Words { pub map: HashMap<String, String>, pub lang: String }
impl Words {
    pub fn tr(&self, s: &str) -> String { self.map.get(s).cloned().or_else(|| {
        extra(&self.lang, s)
    }).unwrap_or_else(|| s.to_string()) }
    /// Перевод с подстановкой: вместо {}, {:.0f}, {:g}… по порядку — готовые строки.
    pub fn trf(&self, s: &str, args: &[&str]) -> String {
        let mut t = self.tr(s);
        let why: Vec<String> = if s.starts_with("нет связи") { args.iter().map(|a| self.tr(a)).collect() } else { vec![] }; // причина тоже на языке программы
        let why: Vec<&str> = why.iter().map(|a| a.as_str()).collect();
        let args = if why.is_empty() { args } else { &why };
        let mut from = 0;
        for a in args {
            if let Some(i) = t[from..].find('{').map(|i| i + from) { if let Some(j) = t[i..].find('}') { t.replace_range(i..i + j + 1, a); from = i + a.len(); } }
        }
        t
    }
}

pub struct Store {
    pub data: Map<String, Value>,
    own: BTreeSet<String>, // разделы, которые меняли здесь
    path: PathBuf,
    pub words: Arc<Words>,
    pub root: PathBuf, // папка с данными
    pub read_only: bool,
}

fn read(p: &PathBuf) -> Option<Map<String, Value>> {
    let s = std::fs::read_to_string(p).ok()?;
    match serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

/// Папка с настройками и переводами. У установленной программы она рядом с exe — та же, что была у версии на Python: настройки переживают обновление.
fn data_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let own = exe.with_file_name("desktop-widgets");
    #[cfg(not(feature = "public"))]
    if !own.is_dir() { if let Some(p) = exe.ancestors().map(|a| a.join("виджеты")).find(|p| p.join("config.json").exists()) { return p; } }
    for d in [&own, &exe.with_file_name("dynamic-island")] { let _ = std::fs::create_dir_all(d); }
    own
}
/// Язык, пока его не выбрали: как у Windows — русский для России и соседей, иначе английский.
pub fn system_lang() -> &'static str {
    match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff { 0x22 => "uk", 0x0a => "es", 0x19 | 0x23 | 0x3f | 0x40 | 0x43 | 0x28 => "ru", _ => "en" }
}

impl Store {
    pub fn load() -> Store {
        let root = std::env::var("LIQUID_DATA").map(PathBuf::from).unwrap_or_else(|_| data_dir());
        let path = std::env::current_exe().unwrap_or_default().with_file_name("state.json");
        let mut data = read(&root.join("config.json")).unwrap_or_default();
        let mut own = BTreeSet::new();
        for (k, v) in read(&path).unwrap_or_default() {
            own.insert(k.clone());
            data.insert(k, v);
        }
        let lang = data.get("app").and_then(|a| a.get("lang")).and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| system_lang().into());
        let words = if lang == "ru" { None } else { read(&root.join(format!("lang_{lang}.json"))) }
            .unwrap_or_default().into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect();
        *LANG.lock().unwrap() = lang.clone();
        Store { data, own, path, words: Arc::new(Words { map: words, lang }), root, read_only: false }
    }
    /// Сменить язык на ходу: слова перечитываются, перезапуск не нужен.
    pub fn set_lang(&mut self, lang: &str) {
        self.set("app", "lang", lang.into());
        *LANG.lock().unwrap() = lang.into();
        let map = if lang == "ru" { None } else { read(&self.root.join(format!("lang_{lang}.json"))) }.unwrap_or_default().into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect();
        self.words = Arc::new(Words { map, lang: lang.into() });
        self.save();
    }
    pub fn own_file() -> PathBuf { std::env::current_exe().unwrap_or_default().with_file_name("state.json") }
    /// Копия настроек только для примерки (раздел app), ничего не сохраняет.
    pub fn view(st: &Store) -> Store {
        let mut data = Map::new();
        data.insert("app".into(), st.section("app"));
        Store { data, own: BTreeSet::new(), path: PathBuf::new(), words: st.words.clone(), root: st.root.clone(), read_only: true }
    }
    pub fn lang(&self) -> &str { &self.words.lang }
    pub fn tr(&self, s: &str) -> String { self.words.tr(s) }
    pub fn trf(&self, s: &str, args: &[&str]) -> String { self.words.trf(s, args) }
    /// Раздел целиком — копией, для фонового потока.
    pub fn section(&self, sec: &str) -> Value { self.data.get(sec).cloned().unwrap_or_else(|| Value::Object(Map::new())) }
    pub fn get(&self, sec: &str, key: &str) -> Option<&Value> {
        self.data.get(sec)?.get(key).filter(|v| !v.is_null())
    }
    pub fn str(&self, sec: &str, key: &str, or: &str) -> String {
        self.get(sec, key).and_then(|v| v.as_str()).unwrap_or(or).to_string()
    }
    pub fn num(&self, sec: &str, key: &str) -> Option<f64> {
        self.get(sec, key).and_then(|v| v.as_f64())
    }
    pub fn flag(&self, sec: &str, key: &str, or: bool) -> bool {
        self.get(sec, key).and_then(|v| v.as_bool()).unwrap_or(or)
    }
    pub fn set(&mut self, sec: &str, key: &str, v: Value) {
        let s = self.data.entry(sec).or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(m) = s {
            if v.is_null() { m.remove(key); } else { m.insert(key.into(), v); }
        }
        self.own.insert(sec.into());
    }
    pub fn unset(&mut self, sec: &str, key: &str) { if let Some(m) = self.data.get_mut(sec).and_then(|v| v.as_object_mut()) { m.shift_remove(key); self.own.insert(sec.into()); } }
    /// Убрать раздел совсем (удалённая копия виджета).
    pub fn drop(&mut self, sec: &str) { self.data.shift_remove(sec); self.own.remove(sec); }
    pub fn save(&self) {
        if self.read_only { return; }
        let m: Map<String, Value> = self.own.iter().filter_map(|k| Some((k.clone(), self.data.get(k)?.clone()))).collect();
        // через временный файл: оборванная запись не портит настройки
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(&m).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }
}
