//! Снимки всех видов острова в файлы, чтобы сверять с версией на Python: --island-shot ПАПКА [тема] [light].
use super::*;
pub fn shots() -> Result<()> {
    let args: Vec<String> = std::env::args().skip_while(|a| a != "--island-shot").skip(1).collect();
    let (dir, skin, light) = (&args[0], args.get(1).filter(|a| *a != "light"), args.iter().any(|a| a == "light"));
    let mut i = Isl::new(true)?;
    i.set.set("on_streams", false.into());
    if let Some(s) = skin { i.st.set("app", "skin", s.as_str().into()); }
    if light { i.st.set("app", "theme", "light".into()); }
    i.restyle(true);
    i.hot = "ctrl+alt+i".into();
    i.mon.scale = 1.0;
    let u = time::unix();
    // подложка: та же картинка 183×33, что и у Python
    if let Some(p) = crate::pic::file(&format!("{dir}/under.png"), 4096) {
        let s = glass::shrink(&p, 0, 0, p.w as i32, p.h as i32, p.w as usize, p.h as usize);
        i.bg = Some(Rc::new(Img::new(glass::frost(s, i.look.blur, i.look.haze, Some(i.dark), true).0)));
    }
    if let Some(p) = crate::pic::file(&format!("{dir}/cover.png"), 320) { i.color = Some(p.accent()); i.cover = Some(Rc::new(Img::new(p))); }
    i.music = Some(media::State { title: "Песня с длинным названием".into(), artist: "Исполнитель".into(), app: "Spotify".into(), source: "spotify", playing: false, position: 83.0, duration: 214.0, read: Instant::now(), cover: None, shuffle: true, repeat: 1, can_shuffle: true, can_repeat: true, can_seek: true });
    i.wx = load(&PathBuf::from(format!("{dir}/weather.json"))).map(|m| read_weather(&Value::Object(m)));
    i.now = sense::State { mic: vec!["Discord".into(), "OBS".into()], ..Default::default() };
    i.vol = Some((0.42, false));
    i.agent = agents::Now { who: "claude", state: "edit", detail: "island.rs".into(), started: Some(u - 75.0), finished: false };
    for (k, v) in [("duration", 300.0.into()), ("end", (u + 185.5).into())] { i.st.set("timer", k, v); }
    i.st.unset("timer", "left");
    for (k, v) in [("mode", "work".into()), ("preset", "25/5".into()), ("left", 754.5.into())] { i.st.set("focus", k, v); }
    i.st.unset("focus", "end");
    i.st.unset("focus", "done");
    i.last_call = Some(sense::Call { app: "Discord".into(), color: 0x5865F2, open: Some("discord://"), since: u - 754.0, exe: "discord".into() });
    let thumb = i.cover.clone();
    let views = ["music", "timer", "focus", "agent", "call", "privacy", "weather", "clock", "newyear"];
    let mut all: Vec<(String, View, Option<Toast>)> = vec![("music_2".into(), view("music", 2), None), ("line_0".into(), view("line", 0), None)];
    for v in views { for b in 0..2 { all.push((format!("{v}_{b}"), view(v, b), None)); } }
    let t = |k: &'static str| Toast { kind: k, name: "fifine Headset".into(), code: "RU".into(), text: "Скопированный текст подлиннее, чтобы не влез".into(), title: "Аня".into(), app: "Telegram".into(), color: 0x2AABEE, precip: "rain".into(), event: "start".into(), minutes: 23.0, temp: Some(4), size: (1920, 1080), ..Default::default() };
    for k in ["volume", "clip", "caps", "device", "weather", "layout", "shot", "notif", "island"] { all.push((format!("toast_{k}"), View { kind: "toast", big: 0, toast: k }, Some(Toast { img: thumb.clone().filter(|_| k == "shot"), name: if k == "layout" { "Русский".into() } else { t(k).name }, ..t(k) }))); }
    for (w, st) in [("codex", "run"), ("codex", "think"), ("antigravity", "read"), ("antigravity", "sleep"), ("claude", "ask"), ("claude", "oops"), ("claude", "party"), ("claude", "web")] { all.push((format!("ag-{w}-{st}"), view("agent", 1), None)); }
    all.push(("x_anim".into(), view("clock", 0), None));
    all.push(("x_swap".into(), view("timer", 0), None));
    all.push(("x_cam".into(), view("privacy", 0), None));
    all.push(("x_mute".into(), View { kind: "toast", big: 0, toast: "volume" }, Some(t("volume"))));
    all.push(("x_capson".into(), View { kind: "toast", big: 0, toast: "caps" }, Some(t("caps"))));
    for (n, precip, ev) in [("snow", "snow", "start"), ("storm", "storm", "start"), ("stop", "rain", "stop")] { all.push((format!("x_w{n}"), View { kind: "toast", big: 0, toast: "weather" }, Some(Toast { precip: precip.into(), event: ev.into(), at: "18:30".into(), minutes: 90.0, ..t("weather") }))); }
    for (name, v, toast) in all {
        i.caps = name == "x_capson";
        i.vol = Some((0.42, name == "x_mute"));
        i.now.cam = if name == "x_cam" { vec!["Zoom".into()] } else { vec![] };
        let mut ag: (&'static str, &'static str) = ("claude", "edit");
        if name.starts_with("ag-") {
            let q: Vec<&str> = name.split('-').collect();
            ag = (agents::NAMES.iter().find(|n| n.0 == q[1]).unwrap().0, ["run", "think", "read", "sleep", "ask", "oops", "party", "web"].into_iter().find(|s| *s == q[2]).unwrap());
        }
        (i.agent.who, i.agent.state) = ag;
        i.swap = (name == "x_swap").then(|| (Instant::now() - Duration::from_millis(125), r(700.0, 8.0, 36.0, 36.0), "focus"));
        i.toast = toast;
        i.view = Some(v);
        i.ny = if v.big == 1 { ("count", 7.3) } else { ("count", 42.0) };
        i.items = vec![("timer", "run"), ("focus", "work"), ("agent", "edit"), ("call", "on"), ("music", "pause")];
        if v.kind == "focus" { i.items[1].1 = "pause"; }
        i.items[2].1 = ag.1;
        i.items.sort_by_key(|k| k.0 != v.kind);
        let (w, h) = i.view_size(v);
        i.w.jump(w); i.h.jump(h); i.alpha.jump(1.0);
        let b = (h <= H && v.kind != "line") as u8 as f32;
        for s in [&mut i.bub, &mut i.bub2, &mut i.wbub] { s.jump(b); }
        if name == "x_anim" { i.bub.jump(0.5); i.wbub.jump(0.4); i.bub2.jump(0.3); }
        if name == "x_swap" { i.bub.jump(0.0); i.bub2.jump(0.0); }
        let (_, a, c) = i.primary();
        (i.bub_w, i.bub2_w) = (pill_w(a), pill_w(c));
        i.render()?;
        let (w, h, px) = (i.s.content.w, i.s.content.h, i.g.read(&i.s.content)?);
        let mut f = b"BM".to_vec();
        for v in [54 + px.len() as u32, 0, 54, 40, w, (h as i32).wrapping_neg() as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] { f.extend(v.to_le_bytes()); }
        f.extend(&px);
        let _ = std::fs::write(format!("{dir}/rs_{name}.bmp"), f);
    }
    Ok(())
}
