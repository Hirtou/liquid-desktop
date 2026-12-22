//! Инструменты Windows одной кнопкой. Отсюда ничего не выключается и не удаляется — только открывается.
use super::*;
use crate::paint::*;
/// (ключ, подпись, полное название, цвет, что запустить, параметры)
pub const TOOLS: [(&str, &str, &str, u32, &str, &str); 19] = [
    ("terminal", "Терминал", "Терминал Windows", 0x3a4253, "wt.exe", ""), ("cmd", "Cmd", "Командная строка", 0x2b2d33, "cmd.exe", ""), ("powershell", "PowerShell", "Windows PowerShell", 0x2f6bd9, "powershell.exe", ""),
    ("taskmgr", "Задачи", "Диспетчер задач", 0x36c37a, "taskmgr.exe", ""), ("devmgmt", "Устройства", "Диспетчер устройств", 0x8b7cf6, "devmgmt.msc", ""), ("network", "Сеть", "Параметры сети и интернета", 0x38bdf8, "ms-settings:network-status", ""),
    ("adapters", "Адаптеры", "Сетевые подключения (адаптеры)", 0x22c3b4, "control.exe", "ncpa.cpl"), ("regedit", "Реестр", "Редактор реестра", 0x58a6ff, "regedit.exe", ""), ("services", "Службы", "Службы Windows", 0x9aa3b5, "services.msc", ""),
    ("control", "Панель", "Панель управления", 0xf59e42, "control.exe", ""), ("disks", "Диски", "Управление дисками", 0xf472b6, "diskmgmt.msc", ""), ("events", "События", "Просмотр событий", 0xfbbf24, "eventvwr.msc", ""),
    ("run", "Выполнить", "Окно «Выполнить» (Win+R)", 0x6b7280, "shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}", ""), ("msinfo", "Сведения", "Сведения о системе", 0x60a5fa, "msinfo32.exe", ""),
    ("sound", "Звук", "Звук: устройства воспроизведения и записи", 0xff7a7a, "control.exe", "mmsys.cpl"), ("apps", "Программы", "Установленные приложения", 0xa3e635, "ms-settings:appsfeatures", ""),
    ("env", "Переменные", "Переменные среды", 0xc084fc, "rundll32.exe", "sysdm.cpl,EditEnvironmentVariables"), ("power", "Питание", "Электропитание", 0xfacc15, "control.exe", "powercfg.cpl"),
    ("startup", "Автозапуск", "Приложения в автозагрузке", 0xfb923c, "ms-settings:startupapps", ""),
];
const DEFAULT: [&str; 12] = ["terminal", "cmd", "taskmgr", "devmgmt", "network", "adapters", "regedit", "services", "control", "disks", "events", "run"];
fn launch(k: &str) {
    let Some(t) = TOOLS.iter().find(|t| t.0 == k) else { return };
    if crate::win::launch(t.4, t.5) { return; }
    if k == "terminal" && crate::win::launch("powershell.exe", "") { return; } // нет Терминала Windows
    crate::log::line(&format!("инструменты: {k} не открылся ({} {})", t.4, t.5));
    crate::win::launch("explorer.exe", if k == "adapters" { "shell:::{7007ACC7-3202-11D1-AAD2-00805FC1270E}" } else { t.4 });
}
#[derive(Default)]
pub struct Tools { at: Vec<(&'static str, R)>, down: Option<(&'static str, std::time::Instant)> }
impl Tools {
    fn cells(&self, st: &Store) -> (usize, usize) { match shape(self, st).as_str() { "wide" => (8, 3), "row" => (5, 1), _ => (4, 3) } }
    fn chosen(&self, st: &Store) -> Vec<&'static str> {
        let own = st.get("tools", "items").and_then(|v| v.as_array());
        let (c, n) = self.cells(st);
        let v: Vec<&'static str> = match own {
            Some(a) => a.iter().filter_map(|x| TOOLS.iter().find(|t| Some(t.0) == x.as_str()).map(|t| t.0)).collect(),
            None if c == 8 => TOOLS.iter().map(|t| t.0).collect(),
            None => DEFAULT.to_vec(),
        };
        if own.is_some() { v } else { v.into_iter().take(c * n).collect() }
    }
    fn hit(&self, at: (f32, f32)) -> Option<&'static str> { self.at.iter().find(|a| a.1.has(at)).map(|a| a.0) }
}
impl Widget for Tools {
    fn key(&self) -> &'static str { "tools" }
    fn title(&self) -> &'static str { "Инструменты" }
    fn about(&self) -> &'static str { "Терминал, cmd, диспетчеры задач и устройств, сеть, реестр, службы — одним кликом" }
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[("grid", "Сетка 4×3"), ("wide", "Широкий: все"), ("row", "В ряд")] }
    fn size(&self, st: &Store) -> (f32, f32) { match shape(self, st).as_str() { "wide" => grid(4, 2), "row" => grid(2, 1), _ => grid(2, 2) } }
    fn every(&self, _: &Store) -> Duration { Duration::from_millis(if self.down.is_some() { 160 } else { 3_600_000 }) }
    fn tick(&mut self, _: &mut Store) -> bool { if self.down.is_some_and(|d| d.1.elapsed().as_millis() >= 150) { self.down = None; return true; } false }
    fn click(&mut self, at: (f32, f32), _: &mut Store) -> Hit {
        let Some(k) = self.hit(at) else { return Hit::No };
        self.down = Some((k, std::time::Instant::now()));
        launch(k);
        Hit::Used
    }
    fn tip(&self, at: (f32, f32), st: &Store) -> Option<String> { let k = self.hit(at)?; Some(st.tr(TOOLS.iter().find(|t| t.0 == k)?.2)) }
    fn menu(&self, st: &Store) -> Vec<Menu> {
        let c = self.chosen(st);
        let mut v: Vec<Menu> = TOOLS.iter().enumerate().map(|(i, t)| item(st.tr(t.2), c.contains(&t.0), i as u32 + 1)).collect();
        v.extend([Menu::Line, item(st.tr("Как было"), false, 90)]);
        vec![Menu::Sub(st.tr("Что показывать"), v)]
    }
    fn command(&mut self, id: u32, st: &mut Store) {
        if id == 90 { st.set("tools", "items", serde_json::Value::Null); }
        else if let Some(t) = TOOLS.get(id as usize - 1) {
            let c = self.chosen(st);
            let v: Vec<&str> = TOOLS.iter().map(|x| x.0).filter(|x| c.contains(x) != (*x == t.0)).collect(); // порядок — как в списке
            st.set("tools", "items", v.into());
        }
        st.save();
    }
    fn paint(&mut self, p: &Paint, st: &Store) {
        let q = r(14.0, 12.0, p.card.w - 28.0, p.card.h - 22.0);
        p.text(r(q.x + 2.0, q.y, q.w, 20.0), &st.tr("Инструменты"), p.fg, 15.0, Font::Semi, Al::Left);
        let (cols, rows) = self.cells(st);
        let mut keys = self.chosen(st);
        keys.truncate(cols * rows);
        let top = q.y + 26.0;
        let (cw, ch) = (q.w / cols as f32, (q.bottom() - top) / rows as f32);
        let side = (cw - 22.0).min(ch - 30.0).min(46.0);
        let names: Vec<String> = keys.iter().map(|k| st.tr(TOOLS.iter().find(|t| t.0 == *k).unwrap().1)).collect();
        let px = fit_px(&names.iter().map(|s| s.as_str()).collect::<Vec<_>>(), Font::Ui, 11.0, 8.0, cw - 4.0);
        self.at.clear();
        for (i, k) in keys.iter().enumerate() {
            let cx = q.x + cw * (i % cols) as f32 + cw / 2.0;
            let t = r(cx - side / 2.0, top + ch * (i / cols) as f32 + (ch - side - 16.0) / 2.0, side, side);
            self.at.push((k, r(t.x - 6.0, t.y - 4.0, side + 12.0, side + 22.0)));
            let small = if self.down.is_some_and(|d| d.0 == *k) { 0.06 * side } else { 0.0 }; // нажатие — плитка чуть меньше
            let side = side - 2.0 * small;
            p.put_at(t.x + small, t.y + small, side / 100.0, 0.0, || glyph(p, k, rgb(TOOLS.iter().find(|x| x.0 == *k).unwrap().3)));
            p.text(r(cx - cw / 2.0 + 2.0, t.bottom() - small + 3.0, cw - 4.0, 16.0), &names[i], alpha(p.fg, 165.0), px, Font::Ui, Al::Center);
        }
        if keys.is_empty() { p.text(r(q.x, top, q.w, q.bottom() - top), &st.tr("Правый клик → «Что показывать»"), alpha(p.fg, 165.0), 11.0, Font::Ui, Al::Center); }
    }
}
/// Значок в квадрате 100×100: плитка своего цвета, на ней белый рисунок.
fn glyph(p: &Paint, k: &str, bg: Col) {
    let acc = darker(bg, 1.35);
    let w = |a: f32| alpha([1.0; 4], a);
    let (w1, w2, w3) = (w(255.0), w(150.0), w(90.0));
    let rr = |x: f32, y: f32, a: f32, b: f32, q: f32, c: Col| p.round(r(x, y, a, b), q, c);
    rr(0.0, 0.0, 100.0, 100.0, 28.0, bg);
    match k {
        "terminal" => {
            rr(18.0, 24.0, 64.0, 54.0, 10.0, w1);
            p.fill(&p.join(&p.slab(r(18.0, 24.0, 64.0, 14.0), 10.0), &p.slab(r(18.0, 31.0, 64.0, 7.0), 0.0), false), acc);
            for i in 0..3 { p.dot((26.0 + 7.0 * i as f32, 31.0), 2.3, w(170.0 - i as f32 * 40.0)); }
            p.lines(&[(29.0, 48.0), (39.0, 56.0), (29.0, 64.0)], acc, 6.0);
            p.line((45.0, 66.0), (62.0, 66.0), acc, 6.0, false);
        }
        "cmd" => {
            rr(16.0, 24.0, 68.0, 54.0, 10.0, w(38.0));
            p.frame(r(16.0, 24.0, 68.0, 54.0), 10.0, w(120.0), 2.0);
            p.text(r(16.0, 30.0, 68.0, 34.0), "C:\\>", w1, 21.0, Font::Mono, Al::Center);
            rr(56.0, 60.0, 14.0, 5.0, 2.0, rgb(0x36e07a));
        }
        "powershell" => { p.poly(&[(24.0, 27.5), (54.0, 47.5), (24.0, 67.5), (24.0, 57.5), (40.0, 47.5), (24.0, 37.5)], w1); rr(52.0, 61.5, 26.0, 8.0, 4.0, w1); }
        "taskmgr" => {
            rr(16.0, 22.0, 68.0, 56.0, 12.0, w1);
            for y in [38.0, 50.0, 62.0] { p.line((22.0, y), (78.0, y), alpha(acc, 50.0), 1.5, false); }
            let v = [(22.0, 58.0), (32.0, 58.0), (39.0, 40.0), (47.0, 66.0), (55.0, 48.0), (62.0, 54.0), (78.0, 54.0)];
            let mut a = v.to_vec();
            a.extend([(78.0, 70.0), (22.0, 70.0)]);
            p.poly(&a, alpha(acc, 45.0));
            p.lines(&v, acc, 4.5);
        }
        "devmgmt" => {
            for t in [36.0, 46.0, 56.0] { rr(t, 16.0, 8.0, 14.0, 2.0, w2); rr(t, 70.0, 8.0, 14.0, 2.0, w2); rr(16.0, t, 14.0, 8.0, 2.0, w2); rr(70.0, t, 14.0, 8.0, 2.0, w2); }
            rr(27.0, 27.0, 46.0, 46.0, 9.0, w1);
            rr(39.0, 39.0, 22.0, 22.0, 5.0, acc);
            rr(43.0, 43.0, 6.0, 6.0, 2.0, w(120.0));
        }
        "network" => {
            for (q, c) in [(34.0, w3), (23.0, w2), (12.0, w1)] { p.stroke(&p.arc(r(50.0 - q, 66.0 - q, 2.0 * q, 2.0 * q), 45.0, 90.0), c, 8.0); }
            p.dot((50.0, 66.0), 6.5, w1);
        }
        "adapters" => {
            for (a, b) in [((32.0, 54.0), (32.0, 66.0)), ((68.0, 54.0), (68.0, 66.0)), ((32.0, 66.0), (68.0, 66.0)), ((50.0, 66.0), (50.0, 78.0))] { p.line(a, b, w2, 4.0, false); }
            rr(40.0, 76.0, 20.0, 6.0, 3.0, w1);
            for x in [14.0, 50.0] { rr(x, 24.0, 36.0, 28.0, 6.0, w1); rr(x + 5.0, 29.0, 26.0, 18.0, 3.0, acc); }
        }
        "regedit" => for (x, y) in [(50.0, 36.0), (35.0, 62.0), (65.0, 62.0)] {
            let s = 14.0;
            p.poly(&[(x - s, y - s / 2.0), (x, y), (x, y + s), (x - s, y + s / 2.0)], w(215.0));
            p.poly(&[(x + s, y - s / 2.0), (x, y), (x, y + s), (x + s, y + s / 2.0)], w(160.0));
            p.poly(&[(x, y - s), (x + s, y - s / 2.0), (x, y), (x - s, y - s / 2.0)], w1);
            p.line((x, y), (x, y + s), alpha(acc, 90.0), 1.2, false);
        },
        "services" => {
            let v: Vec<(f32, f32)> = (0..16).flat_map(|i| { let (a, q) = (std::f32::consts::PI * i as f32 / 8.0, if i % 2 == 0 { 34.0 } else { 26.0 }); [-0.17, 0.17].map(|d| (50.0 + (a + d).cos() * q, 50.0 + (a + d).sin() * q)) }).collect();
            p.fill(&p.join(&windows::core::Interface::cast(&p.path(v[0], &[], &v[1..], true)).unwrap(), &p.disc((50.0, 50.0), 10.0, 10.0), true), w1);
            p.circle((50.0, 50.0), 18.0, alpha(acc, 110.0), 3.0);
        }
        "control" => for (y, x) in [(30.0, 62.0), (50.0, 36.0), (70.0, 54.0)] {
            rr(18.0, y - 3.0, 64.0, 6.0, 3.0, w3);
            rr(18.0, y - 3.0, x - 18.0, 6.0, 3.0, w1);
            p.dot((x, y), 9.0, w1);
            p.dot((x, y), 3.5, acc);
        },
        "disks" => {
            p.fill(&p.join(&p.slab(r(22.0, 32.0, 56.0, 38.0), 0.0), &p.disc((50.0, 70.0), 28.0, 10.0), false), w(220.0));
            p.stroke(&p.arc(r(22.0, 44.0, 56.0, 20.0), 180.0, 180.0), alpha(acc, 120.0), 2.5);
            p.oval((50.0, 32.0), 28.0, 10.0, w1);
            p.dot((64.0, 66.0), 3.0, acc);
        }
        "events" => {
            p.poly(&[(26.0, 18.0), (60.0, 18.0), (74.0, 32.0), (74.0, 82.0), (26.0, 82.0)], w1);
            p.poly(&[(60.0, 18.0), (74.0, 32.0), (60.0, 32.0)], w2);
            rr(46.0, 36.0, 8.0, 26.0, 4.0, acc);
            p.dot((50.0, 71.0), 4.5, acc);
        }
        "run" => {
            rr(18.0, 30.0, 50.0, 50.0, 10.0, w(60.0));
            p.frame(r(18.0, 30.0, 50.0, 50.0), 10.0, w1, 5.0);
            p.line((44.0, 56.0), (76.0, 24.0), w1, 7.0, false);
            p.poly(&[(56.0, 20.0), (82.0, 18.0), (80.0, 44.0)], w1);
        }
        "msinfo" => { p.dot((50.0, 50.0), 32.0, w1); p.dot((50.0, 35.0), 5.0, acc); rr(45.5, 44.0, 9.0, 24.0, 4.0, acc); }
        "sound" => {
            p.poly(&[(18.0, 40.0), (32.0, 40.0), (50.0, 24.0), (50.0, 76.0), (32.0, 60.0), (18.0, 60.0)], w1);
            p.stroke(&p.arc(r(46.0, 36.0, 20.0, 28.0), -55.0, 110.0), w1, 6.0);
            p.stroke(&p.arc(r(46.0, 24.0, 34.0, 52.0), -55.0, 110.0), w2, 6.0);
        }
        "apps" => {
            for (i, (x, y)) in [(20.0, 20.0), (54.0, 20.0), (20.0, 54.0), (54.0, 54.0)].into_iter().enumerate() { rr(x, y, 26.0, 26.0, 7.0, if i == 1 { w(140.0) } else { w1 }); }
            rr(60.0, 26.0, 14.0, 14.0, 4.0, acc);
        }
        "env" => { rr(16.0, 30.0, 68.0, 40.0, 12.0, w1); p.text(r(16.0, 30.0, 68.0, 40.0), "{x}", acc, 24.0, Font::Mono, Al::Center); }
        "power" => {
            rr(36.0, 14.0, 7.0, 18.0, 3.0, w1);
            rr(57.0, 14.0, 7.0, 18.0, 3.0, w1);
            p.fill(&p.join(&windows::core::Interface::cast(&p.path((72.0, 46.0), &[[(72.0, 60.0), (62.0, 66.0), (50.0, 66.0)], [(38.0, 66.0), (28.0, 60.0), (28.0, 46.0)]], &[], true)).unwrap(), &p.slab(r(28.0, 30.0, 44.0, 16.2), 0.0), false), w1);
            rr(46.0, 64.0, 8.0, 20.0, 4.0, w1);
            p.poly(&[(52.0, 36.0), (44.0, 50.0), (50.0, 50.0), (47.0, 60.0), (56.0, 45.0), (50.0, 45.0)], acc);
        }
        _ => { rr(20.0, 74.0, 60.0, 8.0, 4.0, w2); p.poly(&[(50.0, 16.0), (74.0, 42.0), (60.0, 42.0), (60.0, 66.0), (40.0, 66.0), (40.0, 42.0), (26.0, 42.0)], w1); }
    }
}
