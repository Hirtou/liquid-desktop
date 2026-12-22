//! Папка: ярлыки, файлы и папки, как на телефоне. Ярлыки со стола переносятся внутрь (и возвращаются обратно).
use super::{picture::{cells, draw_add, px, set_cells, sizes_menu}, *};
use crate::{app::{self, Cmd}, ask, bg::Slot, pane::Kind, paint::*, shellicon, ui::*};
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::core::{GUID, HSTRING};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;

const SIZES: [(u32, u32); 7] = [(1, 1), (2, 1), (2, 2), (3, 1), (3, 2), (4, 1), (4, 2)];
const MAX: usize = 60;
const CELL: (f32, f32) = (76.0, 84.0);
const ICON: f32 = 50.0;
const VIEW: (f32, f32, f32) = (104.0, 112.0, 64.0); // клетка и значок в раскрытой папке

// ---------- файлы ----------
fn known(id: &GUID) -> Option<PathBuf> { unsafe { let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s.map(PathBuf::from) } }
fn desk() -> PathBuf { known(&FOLDERID_Desktop).unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Desktop")) }
fn same(a: &Path, b: &Path) -> bool { a.to_string_lossy().trim_end_matches('\\').to_lowercase() == b.to_string_lossy().trim_end_matches('\\').to_lowercase() }
fn attrs(p: &Path) -> u32 { use std::os::windows::fs::MetadataExt; std::fs::symlink_metadata(p).map(|m| m.file_attributes()).unwrap_or(0) }
fn name(p: &Path) -> String { p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }
/// Где лежат взятые со стола ярлыки: рядом со столом (тот же диск), чтобы перенос был простым переименованием.
fn store() -> Option<PathBuf> {
    let d = desk();
    for base in [d.parent().map(|p| p.join(".liquid-desktop")), Some(d.join(".liquid-desktop"))].into_iter().flatten() {
        if std::fs::create_dir_all(&base).is_ok() { unsafe { let _ = SetFileAttributesW(&HSTRING::from(base.as_os_str()), FILE_ATTRIBUTE_HIDDEN); } return Some(base.join("folder_items")); }
    }
    None
}
fn on_desktop(p: &Path) -> bool {
    let Some(d) = p.parent() else { return false };
    (same(d, &desk()) || known(&FOLDERID_PublicDesktop).is_some_and(|c| same(d, &c))) && p.exists() && !name(p).eq_ignore_ascii_case("desktop.ini") && attrs(p) & 0x6 == 0
}
fn free(dir: &Path, n: &str) -> PathBuf {
    let (stem, ext) = match n.rfind('.') { Some(i) if i > 0 => n.split_at(i), _ => (n, "") };
    std::iter::once(dir.join(n)).chain((2..).map(|i| dir.join(format!("{stem} ({i}){ext}")))).find(|p| !p.exists()).unwrap()
}
/// Снять шифрование, которое файл мог получить от чужой папки. false — не вышло.
fn plain(p: &Path) -> bool {
    if attrs(p) & 0x4000 != 0 { unsafe { let _ = DecryptFileW(&HSTRING::from(p.as_os_str()), 0); } }
    attrs(p) & 0x4000 == 0
}
/// Перенести; на другой диск — только файлы (сначала копия, потом удаление старого).
fn relocate(a: &Path, b: &Path) -> std::io::Result<()> {
    std::fs::rename(a, b).or_else(|e| if a.is_file() && e.raw_os_error() == Some(17) { std::fs::copy(a, b).and_then(|_| std::fs::remove_file(a)) } else { Err(e) })
}
/// Общий стол принадлежит всем: Windows спросит разрешение.
fn as_admin(a: &Path, b: &Path) -> bool {
    use windows::Win32::System::Threading::WaitForSingleObject;
    let q = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
    let s: Vec<u8> = format!("Move-Item -LiteralPath {} -Destination {} -Force", q(a), q(b)).encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let args = HSTRING::from(format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", crate::crypt::base64(&s)));
    let (verb, exe) = (HSTRING::from("runas"), HSTRING::from("powershell.exe"));
    unsafe {
        let mut i = SHELLEXECUTEINFOW { cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: windows::core::PCWSTR(verb.as_ptr()), lpFile: windows::core::PCWSTR(exe.as_ptr()), lpParameters: windows::core::PCWSTR(args.as_ptr()), ..Default::default() };
        if ShellExecuteExW(&mut i).is_err() || i.hProcess.is_invalid() { return false; }
        WaitForSingleObject(i.hProcess, 120_000);
        let _ = windows::Win32::Foundation::CloseHandle(i.hProcess);
    }
    b.exists() && !a.exists()
}
fn take(p: &Path, key: &str) -> Option<PathBuf> {
    let dir = store()?.join(key);
    std::fs::create_dir_all(&dir).ok()?;
    let to = free(&dir, &name(p));
    match relocate(p, &to) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && p.parent().is_some_and(|d| known(&FOLDERID_PublicDesktop).is_some_and(|c| same(d, &c))) => if !as_admin(p, &to) { crate::log::line("папка: ярлык с общего стола не перенесён (нет разрешения)"); return None; },
        Err(e) => { crate::log::line(&format!("папка: со стола не перенеслось: {e}")); return None; }
    }
    if !plain(&to) { let _ = relocate(&to, p); crate::log::line("папка: ярлык зашифровался при переносе — оставлен на столе"); return None; }
    Some(to)
}
fn give_back(stored: &Path, original: &Path) -> bool {
    if !stored.exists() { return true; }
    let dir = original.parent().filter(|d| d.is_dir() && !known(&FOLDERID_PublicDesktop).is_some_and(|c| same(d, &c))).map(Path::to_path_buf).unwrap_or_else(desk);
    plain(stored);
    let to = free(&dir, &name(original));
    if let Err(e) = relocate(stored, &to) { crate::log::line(&format!("папка: на стол не вернулось: {e}")); return false; }
    if !plain(&to) { crate::log::line("папка: ярлык на столе зашифрован — Проводник может его не открыть"); }
    true
}
pub fn label(path: &str) -> String {
    let n = path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path);
    let l = n.to_lowercase();
    for e in [".lnk", ".url", ".exe", ".appref-ms"] { if l.ends_with(e) && n.len() > e.len() { return n[..n.len() - e.len()].to_string(); } }
    n.to_string()
}
fn draw_icon(p: &Paint, q: R, path: &str, press: f32) {
    let q = r(q.cx() - q.w * press / 2.0, q.cy() - q.h * press / 2.0, q.w * press, q.h * press);
    match shellicon::get(path) { Some(i) => p.image(&i, q, None), None => p.round(r(q.x + 4.0, q.y + 4.0, q.w - 8.0, q.h - 8.0), q.w * 0.22, if p.dark { white(40.0) } else { [0.0, 0.0, 0.0, 30.0 / 255.0] }) }
}
fn ink(dark: bool) -> Col { if dark { rgb(0xf0f1f6) } else { rgb(0x1c1d22) } }

// ---------- виджет ----------
type Moved = Vec<(String, Option<String>)>; // где теперь, откуда взят
pub struct Folder { key: &'static str, job: Slot<Moved>, queue: Vec<String>, hits: Vec<(R, Option<String>)>, down: Option<Option<String>>, target: String, open: bool, drag: Option<(String, (f32, f32), bool)> }
/// Программу удаляют: все ярлыки, унесённые виджетами «Папка», — обратно на стол.
pub fn release_all(st: &mut Store) {
    let keys: Vec<String> = st.data.iter().filter(|(_, v)| v["moved"].as_object().is_some_and(|m| !m.is_empty())).map(|(k, _)| k.clone()).collect();
    for k in keys { Folder::new(k.leak()).release(st); }
}
impl Folder {
    pub fn new(key: &'static str) -> Folder { Folder { key, job: Slot::default(), queue: vec![], hits: vec![], down: None, target: String::new(), open: false, drag: None } }
    fn cells(&self, st: &Store) -> (u32, u32) { cells(st, self.key, &SIZES, (2, 1)) }
    fn items(&self, st: &Store) -> Vec<String> { st.get(self.key, "items").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default() }
    fn set_items(&self, v: Vec<String>, st: &mut Store) { st.set(self.key, "items", super::picture::unique(v, MAX).into()); st.save(); }
    fn from(&self, st: &Store, path: &str) -> Option<String> { st.get(self.key, "moved")?.get(path)?.as_str().map(String::from) }
    fn note(&self, stored: &str, original: Option<&str>, st: &mut Store) {
        let mut m = st.get(self.key, "moved").cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
        match original { Some(o) => m[stored] = o.into(), None => { m.as_object_mut().unwrap().shift_remove(stored); } }
        st.set(self.key, "moved", m);
    }
    fn name(&self, st: &Store) -> String { Some(st.str(self.key, "title", "")).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| st.tr("Папка")) }
    fn labels(&self, st: &Store) -> bool { st.flag(self.key, "labels", true) }
    /// Добавить: перенос со стола может спросить разрешение, поэтому — в фоне.
    fn add(&mut self, v: Vec<String>, st: &Store) {
        let have = self.items(st);
        self.queue.extend(v.into_iter().map(|p| p.replace('/', "\\")).filter(|p| !have.contains(p)));
        if self.queue.is_empty() || self.job.busy() { return; }
        let room = MAX.saturating_sub(have.len());
        let (v, move_it, key) = (std::mem::take(&mut self.queue).into_iter().take(room).collect::<Vec<_>>(), st.flag(self.key, "take_desktop", true), self.key);
        self.job.run(move || v.into_iter().map(|p| match (move_it && on_desktop(Path::new(&p))).then(|| take(Path::new(&p), key)).flatten() { Some(to) => (to.to_string_lossy().into_owned(), Some(p)), None => (p, None) }).collect());
    }
    fn remove(&mut self, path: &str, st: &mut Store) {
        if let Some(o) = self.from(st, path) { if !give_back(Path::new(path), Path::new(&o)) { return; } self.note(path, None, st); }
        let v = self.items(st).into_iter().filter(|p| p != path).collect();
        self.set_items(v, st);
    }
    fn release(&mut self, st: &mut Store) {
        let v: Vec<String> = st.get(self.key, "moved").and_then(|m| m.as_object()).map(|m| m.keys().cloned().collect()).unwrap_or_default();
        for p in v { self.remove(&p, st); }
    }
    fn view(&mut self, st: &Store) {
        let n = self.items(st).len().max(1);
        let (cols, rows) = (n.min(4).max(3), n.div_ceil(4).min(4));
        self.open = true;
        app::send(Cmd::Open(self.key, Kind::Popup, (cols as f32 * VIEW.0 + 48.0, rows as f32 * VIEW.1 + 86.0), self.name(st)));
    }
    fn start(&self, path: &str) { crate::win::open(path); }
    fn under(&self, at: (f32, f32)) -> Option<Option<String>> { self.hits.iter().find(|h| h.0.has(at)).map(|h| h.1.clone()) }
    fn item_menu(&self, path: &str, st: &Store) -> Vec<Menu> {
        let own = self.from(st, path).is_some();
        let mut v = vec![item(st.tr("Открыть"), false, 60)];
        if !own && Path::new(path).exists() { v.push(item(st.tr("Показать в Проводнике"), false, 61)); }
        v.extend([Menu::Line, item(st.tr(if own { "Вернуть на рабочий стол" } else { "Убрать из папки" }), false, 62)]);
        v
    }
}
impl Widget for Folder {
    fn key(&self) -> &'static str { self.key }
    fn title(&self) -> &'static str { "Папка" }
    fn about(&self) -> &'static str { "Ярлыки программ, файлы и папки — как папка на телефоне" }
    fn size(&self, st: &Store) -> (f32, f32) { px(self.cells(st)) }
    fn takes_files(&self) -> bool { true }
    fn tick(&mut self, st: &mut Store) -> bool { shellicon::stale(&self.items(st)) }
    fn woke(&mut self, st: &mut Store) -> bool {
        let icons = shellicon::take();
        let Some(v) = self.job.take() else { return icons || !self.items(st).is_empty() };
        for (now, was) in &v { if let Some(w) = was { self.note(now, Some(w), st); } }
        let all = [self.items(st), v.into_iter().map(|x| x.0).collect()].concat();
        self.set_items(all, st);
        self.add(vec![], st);
        true
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let (q, items, small) = (p.card, self.items(st), self.cells(st) == (1, 1));
        self.hits.clear();
        if items.is_empty() { draw_add(p, &st.tr("Добавить программы"), &st.tr("или перетащи сюда ярлыки")); return; }
        p.text(r(q.x + 16.0, q.y + 10.0, q.w - 32.0, 20.0), &self.name(st), ink(p.dark), if small { 13.0 } else { 14.0 }, Font::Semi, Al::Left);
        let head = q.y + 30.0;
        if small {
            let a = r(q.x + 18.0, head + 8.0, q.w - 36.0, q.bottom() - head - 22.0);
            let s = a.w.min(a.h);
            for (i, path) in items.iter().take(4).enumerate() { draw_icon(p, r(a.cx() - s / 2.0 + (i % 2) as f32 * s / 2.0 + 5.0, a.y + (i / 2) as f32 * s / 2.0 + 5.0, s / 2.0 - 10.0, s / 2.0 - 10.0), path, 1.0); }
            self.hits.push((q, None));
            return;
        }
        let labels = self.labels(st);
        let ch = if labels { CELL.1 } else { CELL.0 - 10.0 };
        let a = r(q.x + 10.0, head + 6.0, q.w - 20.0, q.bottom() - head - 12.0);
        let (cols, rows) = (((a.w / CELL.0) as usize).max(1), ((a.h / ch) as usize).max(1));
        let (cap, cw, top) = (cols * rows, a.w / cols as f32, a.y + (a.h - rows as f32 * ch) * 0.3);
        let show = if items.len() <= cap { items.len() } else { cap - 1 };
        for i in 0..items.len().min(cap) {
            let c = r(a.x + (i % cols) as f32 * cw, top + (i / cols) as f32 * ch, cw, ch);
            let ic = r(c.cx() - ICON / 2.0, c.y + 6.0, ICON, ICON);
            let text = if i < show {
                draw_icon(p, ic, &items[i], if self.down.as_ref().is_some_and(|d| d.as_ref() == Some(&items[i])) { 0.88 } else { 1.0 });
                self.hits.push((c, Some(items[i].clone())));
                label(&items[i])
            } else { // стопка: что не влезло
                let rest = &items[cap - 1..];
                p.round(ic, ic.w * 0.24, if p.dark { white(34.0) } else { [0.0, 0.0, 0.0, 22.0 / 255.0] });
                let s = (ic.w - 12.0) / 2.0;
                for (j, path) in rest.iter().take(4).enumerate() { draw_icon(p, r(ic.x + 4.0 + (j % 2) as f32 * (s + 4.0), ic.y + 4.0 + (j / 2) as f32 * (s + 4.0), s, s), path, 1.0); }
                let b = r(ic.right() - 26.0, ic.bottom() - 16.0, 30.0, 18.0);
                p.round(b, 9.0, p.accent);
                p.text(b, &format!("+{}", rest.len()), [1.0; 4], 11.0, Font::Semi, Al::Center);
                self.hits.push((c, None));
                st.tr("Ещё")
            };
            if labels { p.text(r(c.x + 3.0, ic.bottom() + 5.0, c.w - 6.0, 16.0), &text, ink(p.dark), 11.0, Font::Ui, Al::Center); }
        }
    }
    fn press(&mut self, at: Option<(f32, f32)>) -> bool { let n = at.and_then(|a| self.under(a)); let was = self.down.is_some(); self.down = n; was || self.down.is_some() }
    fn tap(&mut self, at: (f32, f32), st: &mut Store) -> bool {
        if self.items(st).is_empty() { self.command(22, st); return true; }
        match self.under(at) { Some(Some(p)) => self.start(&p), Some(None) => self.view(st), None => {} }
        true
    }
    fn context(&mut self, at: (f32, f32), st: &Store) -> Option<Vec<Menu>> { let p = self.under(at)??; self.target = p.clone(); Some(self.item_menu(&p, st)) }
    fn dropped(&mut self, v: Vec<String>, _add: bool, st: &mut Store) -> bool { self.add(v, st); true }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let mut v = vec![sizes_menu(st, self.cells(st), &SIZES), item(st.tr("Добавить программы и файлы…"), false, 22), item(st.tr("Положить внутрь папку с диска…"), false, 23)];
        if !self.items(st).is_empty() { v.push(item(st.tr("Открыть папку целиком"), false, 24)); }
        v.extend([item(st.tr("Название…"), false, 25), item(st.tr("Подписи под значками"), self.labels(st), 26), super::flag(st.tr("Со стола — переносить в папку"), st.flag(self.key, "take_desktop", true), 27)]);
        if st.get(self.key, "moved").and_then(|m| m.as_object()).is_some_and(|m| !m.is_empty()) { v.push(item(st.tr("Вернуть всё на рабочий стол"), false, 28)); }
        v.push(item(st.tr("Ещё одна папка"), false, 50));
        v
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        match id {
            0..=6 => { set_cells(st, self.key, SIZES[id as usize]); st.save(); }
            22 => ask::files(self.key, 1, &st.tr("Что положить в папку (можно несколько)"), &st.tr("Программы и ярлыки"), "*.lnk;*.exe;*.url", true, false),
            23 => ask::files(self.key, 1, &st.tr("Папка, которую положить внутрь"), "", "", false, true),
            24 => self.view(st),
            25 => ask::text(self.key, 2, &st.tr("Название папки"), &st.tr("Название:"), &self.name(st), false),
            26 => { let v = !self.labels(st); st.set(self.key, "labels", v.into()); st.save(); }
            27 => { let v = !st.flag(self.key, "take_desktop", true); st.set(self.key, "take_desktop", v.into()); st.save(); }
            28 => self.release(st),
            50 => app::send(Cmd::Copy(self.key)),
            60 => self.start(&self.target.clone()),
            61 => { crate::win::launch("explorer.exe", &format!("/select,\"{}\"", self.target)); }
            62 => { let t = self.target.clone(); self.remove(&t, st); }
            _ => {}
        }
    }
    fn answer(&mut self, id: u32, text: String, st: &mut Store) {
        if id == 2 { st.set(self.key, "title", text.trim().chars().take(40).collect::<String>().into()); st.save(); }
        else { self.add(text.lines().map(String::from).collect(), st); }
    }
    fn erased(&mut self, st: &mut Store) { self.release(st); }
    fn summary(&self, st: &Store) -> String { match self.items(st).len() { 0 => st.tr("Пусто — перетащи сюда ярлыки"), n => st.trf("{} в папке", &[&n.to_string()]) } }

    // ---------- раскрытая папка ----------
    fn pane(&mut self, u: &mut Ui, p: &Paint, st: &mut Store) -> bool {
        let t = 1.0 - (1.0 - u.since(id("open"), 0.22)).powi(3);
        let (w, h) = (p.card.w, p.card.h);
        let k = 0.9 + 0.1 * t;
        let b = r(4.0, 4.0, w - 8.0, h - 8.0);
        let area = r(b.x + 20.0, b.y + 60.0, b.w - 40.0, b.h - 72.0);
        let mut order = self.items(st);
        let cols = ((area.w / VIEW.0).round() as usize).max(1);
        let cw = area.w / cols as f32;
        let max = (order.len().div_ceil(cols) as f32 * VIEW.1 - area.h).max(0.0);
        let mut off = u.mem.get(&id("off")).copied().unwrap_or(0.0);
        off = (off - u.wheel * 60.0).clamp(0.0, max);
        let m = u.m;
        let z = u.zone(id("all"), r(0.0, 0.0, w, h));
        let at = |i: usize, off: f32| r(area.x + (i % cols) as f32 * cw, area.y + (i / cols) as f32 * VIEW.1 - off, cw, VIEW.1);
        let over = if area.has(m) { (0..order.len()).find(|i| at(*i, off).has(m)) } else { None };
        if z.hit { self.drag = over.map(|i| (order[i].clone(), m, false)); }
        let mut to = 0;
        if let Some((path, from, moved)) = &mut self.drag {
            if !*moved && (m.0 - from.0).abs() + (m.1 - from.1).abs() >= 8.0 { *moved = true; }
            if *moved {
                if m.1 > area.bottom() - 16.0 { off = (off + 8.0).min(max); u.live = true; } else if m.1 < area.y + 16.0 { off = (off - 8.0).max(0.0); u.live = true; }
                let (c, row) = ((((m.0 - area.x) / cw).max(0.0) as usize).min(cols - 1), ((m.1 - area.y + off) / VIEW.1).max(0.0) as usize);
                to = (row * cols + c).min(order.len().saturating_sub(1));
                if let Some(i) = order.iter().position(|x| x == path) { let x = order.remove(i); order.insert(to.min(order.len()), x); }
            }
        }
        u.mem.insert(id("off"), off);
        let mut changed = false;
        if u.up { if let Some((path, _, moved)) = self.drag.take() {
            if moved { self.set_items(order.clone(), st); changed = true; }
            else if over.is_some_and(|i| order[i] == path) { app::send(Cmd::Shut(self.key)); self.start(&path); }
        } }
        if let (true, Some(i)) = (u.right, over) {
            self.target = order[i].clone();
            let (v, key) = (self.item_menu(&order[i], st), self.key);
            u.defer(move |a| a.menu = Some((a.hub, v, Box::new(move |a, id| if let Some(i) = a.find(key) { a.wins[i].w.command(id, &mut a.st); a.touched(i); }))));
        }
        p.clip(None, r(0.0, 0.0, w, h), t, None, || p.put_at(w / 2.0 * (1.0 - k), h / 2.0 * (1.0 - k), k, 0.0, || {
            p.round(b, 30.0, if p.dark { alpha(rgb(0x161820), 236.0) } else { alpha(rgb(0xf6f7fb), 240.0) });
            p.frame(r(b.x + 0.5, b.y + 0.5, b.w - 1.0, b.h - 1.0), 30.0, if p.dark { white(60.0) } else { white(220.0) }, 1.0);
            p.text(r(b.x + 24.0, b.y + 14.0, b.w - 48.0, 34.0), &self.name(st), if p.dark { rgb(0xf4f5fa) } else { rgb(0x18191e) }, 20.0, Font::Semi, Al::Left);
            p.crop(area, || for (i, path) in order.iter().enumerate() {
                let c = at(i, off);
                if c.bottom() < area.y || c.y + 8.0 >= area.bottom() { continue; }
                let ic = r(c.cx() - VIEW.2 / 2.0, c.y + 8.0, VIEW.2, VIEW.2);
                let mine = self.drag.as_ref().filter(|d| d.0 == *path);
                if mine.is_some_and(|d| d.2) { p.frame(r(ic.x + 2.0, ic.y + 2.0, ic.w - 4.0, ic.h - 4.0), 16.0, if p.dark { white(70.0) } else { [0.0, 0.0, 0.0, 0.2] }, 1.5); continue; }
                draw_icon(p, ic, path, if mine.is_some() { 0.88 } else { 1.0 });
                p.text(r(c.x + 4.0, ic.bottom() + 7.0, c.w - 8.0, 18.0), &label(path), ink(p.dark), 12.0, Font::Ui, Al::Center);
            });
            if let Some((path, _, true)) = &self.drag { let s = VIEW.2 * 1.12; draw_icon(p, r(m.0 - s / 2.0, m.1 - s / 2.0, s, s), path, 1.0); }
        }));
        let _ = to;
        changed
    }
    fn pane_closed(&mut self, _st: &mut Store) { (self.open, self.drag) = (false, None); }
}
