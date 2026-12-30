//! Виджеты. Каждый знает свой размер, рисует содержимое и отвечает на мышь; стекло, окно и перетаскивание — общие.
use crate::{config::Store, paint::Paint};
use std::time::Duration;
mod air;
mod analog;
mod battery;
mod breathe;
mod calc;
mod calendar;
mod claude;
mod clipboard;
mod clock;
mod countdown;
mod currency;
mod dice;
pub mod folder;
mod focus;
mod gif;
mod gpu;
mod lyrics;
mod habits;
mod meteoclock;
mod moon;
mod network;
mod notes;
mod photo;
pub mod picture;
mod ping;
mod player;
mod processes;
mod progress;
mod quick;
mod stopwatch;
mod sun;
mod system;
mod timer;
mod tools;
mod todo;
mod visualizer;
mod bird;
mod block;
mod volume;
mod water;
mod weather;
mod worldclock;

pub const CELL: f32 = 170.0;
pub const GAP: f32 = 12.0;
pub fn grid(cols: u32, rows: u32) -> (f32, f32) {
    (cols as f32 * CELL + (cols - 1) as f32 * GAP, rows as f32 * CELL + (rows - 1) as f32 * GAP)
}
/// Сколько ячеек по высоте нужно, чтобы влезло h.
pub fn rows_for(h: f32) -> u32 { (((h + GAP) / (CELL + GAP)).ceil() as u32).max(1) }

/// Focus — виджету нужна клавиатура; Grab — тянут ползунок, дальше придут grab().
pub enum Hit { No, Used, Focus, Grab }
pub use crate::win::Menu;
pub fn flag(label: impl Into<String>, on: bool, id: u32) -> Menu { Menu::Flag(label.into(), on, id) }
pub fn item(label: impl Into<String>, on: bool, id: u32) -> Menu { Menu::Item(label.into(), on, id) }

pub trait Widget {
    fn key(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn about(&self) -> &'static str { "" }
    /// (имя, подпись) — «Вид» в меню; первый — обычный.
    fn shapes(&self) -> &'static [(&'static str, &'static str)] { &[] }
    fn size(&self, st: &Store) -> (f32, f32);
    fn paint(&mut self, p: &Paint, st: &Store);
    /// Время обновиться. true — перерисовать.
    fn tick(&mut self, _st: &mut Store) -> bool { false }
    fn every(&self, _st: &Store) -> Duration { Duration::from_secs(1) }
    /// Работает и когда виджет закрыт окном (таймер обязан прозвенеть).
    fn always(&self) -> bool { false }
    fn click(&mut self, _at: (f32, f32), _st: &mut Store) -> Hit { Hit::No }
    /// Короткий клик без перетаскивания.
    fn tap(&mut self, _at: (f32, f32), _st: &mut Store) -> bool { false }
    fn grab(&mut self, _at: (f32, f32), _st: &mut Store, _end: bool) {}
    fn wheel(&mut self, _up: bool, _st: &mut Store) -> bool { false }
    fn double(&mut self, _st: &mut Store) {}
    fn tip(&self, _at: (f32, f32), _st: &Store) -> Option<String> { None }
    /// Мышь над виджетом (None — ушла). true — перерисовать.
    fn hover(&mut self, _at: Option<(f32, f32)>) -> bool { false }
    fn key_char(&mut self, _c: char, _st: &mut Store) -> bool { false }
    fn key_down(&mut self, _vk: u16, _st: &mut Store) -> bool { false }
    /// Фоновая задача закончилась: забрать ответ. true — перерисовать.
    fn woke(&mut self, _st: &mut Store) -> bool { false }
    /// Виджет скрывают или программа закрывается.
    fn leave(&mut self, _st: &mut Store) {}
    fn blur(&mut self) {}
    fn copied(&mut self) -> bool { false }
    fn menu(&self, _st: &Store) -> Vec<Menu> { vec![] }
    fn command(&mut self, _id: u32, _st: &mut Store) {}
    /// Ответ на вопрос из ask.
    fn answer(&mut self, _id: u32, _text: String, _st: &mut Store) {}
    /// Бросили файлы; add — с Ctrl (добавить к тем, что есть).
    fn dropped(&mut self, _files: Vec<String>, _add: bool, _st: &mut Store) -> bool { false }
    fn takes_files(&self) -> bool { false }
    /// Меняется ли размер (Ctrl + колесо).
    fn resizable(&self) -> bool { true }
    /// Листать вбок: тянут — swipe(сдвиг), отпустили — end.
    fn swiping(&self, _st: &Store) -> bool { false }
    fn swipe(&mut self, _dx: f32, _end: bool, _st: &mut Store) {}
    /// Кнопку мыши нажали (None — отпустили или потащили).
    fn press(&mut self, _at: Option<(f32, f32)>) -> bool { false }
    /// Можно ли сейчас колыхаться желе (в игре — нельзя).
    fn jelly(&self) -> bool { true }
    /// Своё меню для места внутри виджета (значок в папке).
    fn context(&mut self, _at: (f32, f32), _st: &Store) -> Option<Vec<Menu>> { None }
    /// Своё окно виджета. true — перерисовать и сам виджет.
    fn pane(&mut self, _ui: &mut crate::ui::Ui, _p: &Paint, _st: &mut Store) -> bool { false }
    /// Тёмное ли это окно; None — как сам виджет.
    fn pane_dark(&self) -> Option<bool> { None }
    fn pane_every(&self) -> Option<Duration> { None }
    fn pane_closed(&mut self, _st: &mut Store) {}
    /// Включили из каталога впервые (спросить город).
    fn first(&mut self, _st: &mut Store) {}
    /// Копию удаляют насовсем.
    fn erased(&mut self, _st: &mut Store) {}
    /// Строка для набора копий: «3 фото».
    fn summary(&self, _st: &Store) -> String { String::new() }
    /// Виден ли сейчас (закрыт окном, скрыт) — чтобы не снимать звук зря.
    fn seen(&mut self, _on: bool) {}
}
pub fn shape(w: &dyn Widget, st: &Store) -> String {
    let s = st.str(w.key(), "shape", "");
    if w.shapes().iter().any(|x| x.0 == s) { s } else { w.shapes().first().map(|x| x.0).unwrap_or("").into() }
}
pub fn all() -> Vec<Box<dyn Widget>> {
    vec![
        Box::new(clock::Clock::default()), Box::new(system::System::new()), Box::new(progress::Progress::default()), Box::new(ping::Ping::new()), Box::new(battery::Battery::default()),
        Box::new(timer::Timer::default()), Box::new(todo::Todo::default()), Box::new(clipboard::Clipboard::default()),
        Box::new(analog::Analog), Box::new(worldclock::World::default()), Box::new(calendar::Calendar::default()), Box::new(countdown::Countdown), Box::new(stopwatch::Stopwatch),
        Box::new(water::Water::default()), Box::new(habits::Habits::default()), Box::new(notes::Notes::default()), Box::new(calc::Calc::default()), Box::new(processes::Processes::default()),
        Box::new(network::Network::default()), Box::new(volume::Volume::default()), Box::new(focus::Focus), Box::new(breathe::Breathe::default()), Box::new(dice::Dice::default()),
        Box::new(moon::Moon::default()), Box::new(quick::Quick::default()),
        Box::new(weather::Weather::default()), Box::new(meteoclock::MeteoClock), Box::new(sun::Sun::default()), Box::new(air::Air::default()), Box::new(currency::Currency::default()),
        Box::new(photo::Photo::new("photo")), Box::new(gif::Gif::new("gif")), Box::new(folder::Folder::new("folder")),
        Box::new(gpu::Gpu::default()), Box::new(visualizer::Visualizer::default()), Box::new(player::Player::default()), Box::new(lyrics::Words::default()), Box::new(claude::Claude::default()), Box::new(tools::Tools::default()), Box::new(block::Block::default()), Box::new(bird::Bird::default()),
    ]
}
pub const COPYABLE: [&str; 3] = ["photo", "gif", "folder"];
/// photo_2 -> photo
pub fn base_of(key: &str) -> &str { match key.rsplit_once('_') { Some((b, n)) if COPYABLE.contains(&b) && n.parse::<u32>().is_ok() => b, _ => key } }
pub fn copy(base: &str, n: u32) -> Option<Box<dyn Widget>> {
    let key: &'static str = Box::leak(format!("{base}_{n}").into_boxed_str()); // копий единицы, имя живёт всю программу
    Some(match base { "photo" => Box::new(photo::Photo::new(key)), "gif" => Box::new(gif::Gif::new(key)), "folder" => Box::new(folder::Folder::new(key)), _ => return None })
}
pub use crate::time::*;
/// Случайное число 0..n.
pub fn rand(n: usize) -> usize {
    // съёмка: случайность каждый раз одна и та же
    #[cfg(feature = "film")] { static X: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x9E3779B97F4A7C15); let o = std::sync::atomic::Ordering::Relaxed; let mut x = X.load(o); x ^= x << 13; x ^= x >> 7; x ^= x << 17; X.store(x, o); if true { return (x >> 11) as usize % n.max(1); } }
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() as usize % n.max(1)
}
/// 1234567 -> 1 234 567
pub fn thousands(s: &str, by: &str) -> String {
    let n = s.len();
    s.chars().enumerate().map(|(i, c)| if i > 0 && (n - i) % 3 == 0 { format!("{by}{c}") } else { c.to_string() }).collect()
}
