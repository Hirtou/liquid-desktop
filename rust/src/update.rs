//! Обновления: раз в 6 часов смотрим последний релиз на GitHub; новее — кнопка в каталоге и трее, скачать и поставить поверх.
use crate::{app::App, bg, bg::Slot, config::Store, log, net, win};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::time::{Duration, Instant};

const API: &str = "https://api.github.com/repos/Hirtou/liquid-desktop/releases/latest";
const SETUP: &str = "LiquidDesktop-setup.exe";
static PERCENT: AtomicI32 = AtomicI32::new(-1);
#[derive(Default)]
pub struct Update { build: Option<Option<String>>, next: Option<Instant>, look: Slot<Result<Option<(String, String)>, String>>, load: Slot<Result<PathBuf, String>>, found: Option<(String, String)>, busy: bool }
/// Номер сборки лежит рядом с программой; запущено из исходников — его нет.
pub fn local(st: &Store) -> Option<String> {
    let b = std::fs::read_to_string(st.root.parent()?.join("version.json")).ok()?;
    match serde_json::from_str::<Value>(b.trim_start_matches('\u{feff}')).ok()?.get("build")? { Value::String(s) => Some(s.clone()), v => Some(v.to_string()) }
}
fn pretty(v: &str) -> String { v.trim_start_matches('v').replace("-alpha", " alpha").replace("-beta", " beta") }
impl Update {
    #[cfg(feature = "film")]
    pub fn demo(&mut self) { self.build = Some(Some("0".into())); self.found = Some((String::new(), "v0.5.5-beta".into())); }
    pub fn build(&self) -> Option<String> { self.build.clone().flatten() }
    /// Надпись на кнопке; None — обновлять нечего.
    pub fn menu(&self, st: &Store) -> Option<String> {
        let f = self.found.as_ref()?;
        if self.busy { return Some(st.trf("Скачиваю… {}%", &[&PERCENT.load(Relaxed).max(0).to_string()])); }
        Some(if f.1.is_empty() { st.tr("Установить обновление") } else { st.trf("Обновить до {}", &[&pretty(&f.1)]) })
    }
}
fn check(build: String) -> Result<Option<(String, String)>, String> {
    let h = [("Accept", "application/vnd.github+json")];
    let rel = net::json_with(API, &h, 15)?;
    let url = |n: &str| rel["assets"].as_array()?.iter().find(|a| a["name"] == n)?["browser_download_url"].as_str().map(String::from);
    let (Some(setup), Some(ver)) = (url(SETUP), url("version.json")) else { return Ok(None) };
    let (code, b) = net::request("GET", &ver, &[], None, 15)?;
    if code != 200 { return Err(code.to_string()); }
    let v: Value = serde_json::from_str(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}')).map_err(|_| "непонятный ответ")?;
    let there = v["build"].as_str().map(String::from).unwrap_or_else(|| v["build"].to_string());
    let tag = rel["tag_name"].as_str().unwrap_or("").to_string();
    log::line(&format!("обновления: у нас {build}, на GitHub {there} ({tag})"));
    Ok((there > build).then_some((setup, tag)))
}
pub fn tick(app: &mut App) {
    if app.upd.build.is_none() {
        let b = local(&app.st);
        log::line(&format!("обновления: сборка {}", b.as_deref().unwrap_or("из исходников — не проверяю")));
        app.upd.build = Some(b);
        app.upd.next = Some(Instant::now() + Duration::from_secs(20));
    }
    let Some(b) = app.upd.build() else { return };
    if app.upd.busy || app.upd.next.is_none_or(|t| Instant::now() < t) { return; }
    app.upd.next = Some(Instant::now() + Duration::from_secs(6 * 3600));
    app.upd.look.run(move || check(b));
}
pub fn woke(app: &mut App) {
    match app.upd.look.take() {
        Some(Ok(Some(f))) => {
            if app.upd.found.is_none() {
                let t = if f.1.is_empty() { app.st.tr("Доступно обновление") } else { app.st.trf("Вышла новая версия {}", &[&pretty(&f.1)]) };
                win::notify(app.hub, &t, &app.st.tr("Нажми, чтобы установить. Настройки и виджеты останутся."));
            }
            app.upd.found = Some(f);
        }
        Some(Err(e)) => { log::line(&format!("обновления: не проверилось ({e}), повтор через 10 минут")); app.upd.next = Some(Instant::now() + Duration::from_secs(600)); }
        _ => {}
    }
    match app.upd.load.take() {
        Some(Ok(p)) => if win::launch(&p.to_string_lossy(), "/SILENT /SUPPRESSMSGBOXES /NOCANCEL /NORESTART") { app.quit = true; } else { app.upd.busy = false; },
        Some(Err(e)) => {
            log::line(&format!("обновления: не скачалось ({e})"));
            app.upd.busy = false;
            win::notify(app.hub, &app.st.tr("Не удалось скачать обновление"), &app.st.tr("Проверь интернет и попробуй ещё раз."));
        }
        None => {}
    }
}
/// Скачать и поставить: по кнопке, пункту в трее или клику по уведомлению.
pub fn go(app: &mut App) {
    let Some((url, _)) = app.upd.found.clone() else { return };
    if app.upd.busy { return; }
    app.upd.busy = true;
    PERCENT.store(0, Relaxed);
    app.upd.load.run(move || {
        let to = std::env::temp_dir().join(SETUP);
        net::download(&url, &to, |p| if PERCENT.swap(p, Relaxed) != p { bg::wake(); })?;
        Ok(to)
    });
}
