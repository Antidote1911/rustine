//! La vraie fenêtre du studio, pilotée sans écran.

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use rustine::document::read_project;
use rustine::settings::{Folders, Settings};
use rustine::ui::Studio;
use rustine_core::json::project_to_json;
use rustine_core::model::*;
use std::path::{Path, PathBuf};

struct Bench {
    h: Harness<'static, Studio>,
    dir: tempfile::TempDir,
}
fn folders(d: &Path) -> Folders {
    Folders { config: d.join("c"), data: d.join("d") }
}
impl Bench {
    fn new(project: &Project) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let f = folders(dir.path());
        Settings { french: false, welcome: false, ..Default::default() }.save(&f.settings());
        let p = dir.path().join("p.rustine");
        std::fs::write(&p, project_to_json(project)).unwrap();
        let mut s = Studio::new(f, Some(&p));
        s.cx.scripted = Some(Default::default());
        let mut b = Self { h: Self::harness(s), dir };
        b.steps(4);
        b
    }
    fn harness(s: Studio) -> Harness<'static, Studio> {
        Harness::builder().with_size(vec2(1500.0, 1700.0)).build_ui_state(|ui, s: &mut Studio| s.frame(ui), s)
    }
    fn steps(&mut self, n: usize) {
        self.h.run_steps(n)
    }
    fn key(&mut self, k: Key) {
        self.keys(Modifiers::NONE, k)
    }
    fn keys(&mut self, m: Modifiers, k: Key) {
        self.h.key_press_modifiers(m, k);
        self.steps(8)
    }
    /// Le dernier, texte simple exclu : le dialogue du dessus.
    fn click(&mut self, name: &str) {
        let label = |n: &egui_kittest::Node| n.accesskit_node().role() == eframe::egui::Role::Label;
        let Some(n) = self.h.query_all_by_label(name).rfind(|n| !label(n)) else { panic!("pas de « {name} » : {}", self.shown()) };
        n.click();
        self.steps(8)
    }
    fn has(&self, name: &str) -> bool {
        self.h.query_all_by_label(name).next().is_some()
    }
    fn press(&mut self, at: Pos2, down: bool) {
        self.h.event(Event::PointerMoved(at));
        self.h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
        self.steps(2)
    }
    fn click_at(&mut self, at: Pos2) {
        self.press(at, true);
        self.press(at, false)
    }
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.press(from, true);
        for k in 1..=4 {
            self.h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
            self.steps(1)
        }
        self.press(to, false)
    }
    /// Un point de la fenêtre du patch.
    fn canvas(&self, x: f32, y: f32) -> Pos2 {
        let r = self.h.get_by_label("Patcher window").rect();
        let s = &self.studio().look.info.skin;
        r.center() - vec2(s.width as f32, s.height as f32) / 2.0 + Vec2::new(x, y)
    }
    fn studio(&self) -> &Studio {
        self.h.state()
    }
    fn project(&self) -> &Project {
        &self.studio().document.project
    }
    fn answer(&mut self, files: &[&Path]) {
        let files = files.iter().map(PathBuf::from).collect();
        self.h.state_mut().cx.scripted.as_mut().unwrap().push_back(files)
    }
    /// Textes à l'écran, pour comprendre un échec.
    fn shown(&self) -> String {
        let nodes = self.h.root().children_recursive();
        nodes.filter_map(|n| n.accesskit_node().label().or(n.accesskit_node().value())).collect::<Vec<_>>().join(" | ")
    }
    fn wait(&mut self, done: impl Fn(&Self) -> bool) {
        for _ in 0..400 {
            if done(self) {
                self.steps(2); // le résultat arrive après le dessin de l'image : il se voit à la suivante
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.steps(1)
        }
        panic!("trop long")
    }
}
fn s(t: &str) -> String {
    t.into()
}

/// Un module de chaque sorte, dont aucun champ n'a sa valeur d'origine quand c'est possible.
fn modules() -> Vec<Module> {
    let bytes = |a: u64| OffsetEntry { offset: a, old_byte: 0xF1, new_byte: 2 };
    vec![
        OffsetPatch {
            target: s("a.exe"),
            entries: vec![bytes(0x123456789), bytes(3)],
            old_size: 0x500,
            new_size: 0x600,
            crc: 0xDEADBEEF,
            check_crc: true,
            skip_old_bytes: true,
            mode: AddrMode::Rva,
            keep_time: true,
            fix_checksum: true,
            try_used: true,
        }
        .into(),
        SnrPatch {
            target: s("b.exe"),
            entries: vec![SnrEntry { search: s("12 ?? 34"), replace: s("?? 01 ??"), nth: 3, comment: s("un\ndeux") }],
            keep_time: true,
            fix_checksum: true,
            try_used: true,
        }
        .into(),
        TextPatch {
            target: s("c.ini"),
            keep_time: true,
            try_used: true,
            entries: vec![TextEntry {
                find: s("a+\nb"),
                replace: s("$0é"),
                regex: true,
                mode: TextMode::InsertAfter,
                ..Default::default()
            }],
        }
        .into(),
        RegistryPatch { text: s("REGEDIT4\n\n[HKEY_CURRENT_USER\\A]\n\"b\"=\"c\"\n"), resolve_env: true, reg64: false }.into(),
        RegistryPaths { reg64: false, entries: vec![RegistryPathEntry { variable: s("v"), key: s("HKCU\\x"), value: s("y"), trim: true }] }
            .into(),
        RegistryCheck {
            key: s("HKCU\\x"),
            value: s("v"),
            kind: 4,
            query: RegQuery::Differs,
            expected: s("z"),
            case_sensitive: true,
            single_wildcard: true,
            multi_wildcard: true,
            reg64: false,
        }
        .into(),
        FileCheck {
            target: s("d.dll"),
            exists: true,
            writable: true,
            check_size: true,
            size: 77,
            check_crc: true,
            crc: 0x1234,
            check_md5: true,
            md5: s("0123456789abcdef0123456789abcdef"),
            check_pattern: true,
            pattern: s("AB ?? CD"),
            at_offset: true,
            offset: 0x40,
        }
        .into(),
        AttachedFile {
            path: s("sous/é.bin"),
            data: vec![1, 2, 3],
            attributes: FileAttributes { hidden: true, readonly: true, system: true, compressed: true, archive: true, executable: true },
            execute: true,
            wait: true,
            delete_after: true,
            parameters: s("-x"),
            to: Destination::Target,
            base: s("a.exe"),
            known: KnownFolder::Desktop,
            if_exists: IfExists::Rename,
            ..Default::default()
        }
        .into(),
        AttachedFile { path: s("%x%/a"), data: vec![1], select_path: true, ..Default::default() }.into(),
        AttachedFolder {
            path: s("mods/fr"),
            to: Destination::Variable,
            base: s("dossier"),
            known: KnownFolder::Desktop,
            if_exists: IfExists::Skip,
            files: vec![FolderFile { path: s("a/b"), data: vec![9], executable: true }],
            empty_folders: vec![s("vide")],
        }
        .into(),
        rustine_core::model::Event { when: EventWhen::Any, stop: false, steps: 4, backward: true }.into(),
        DeleteFile { target: s("e") }.into(),
        MoveFile { source: s("f"), destination: s("g/"), overwrite: true }.into(),
        FileTime { target: s("h"), variable: s("t"), write: true, created: false, accessed: false, modified: true }.into(),
        FindNextFile { folder: s("i"), name: s("*.so"), variable: s("j"), subfolders: true }.into(),
        LogMessage { text: s("bonjour\n%PATH%"), resolve_env: false }.into(),
        WindowsCheck { version: VersionMatch::AtMost, build: 9200, edition: WindowsEdition::Server, arch: WindowsArch::Arm64 }.into(),
        Loader {
            target: s("k.exe"),
            parameters: s("-y"),
            timeout: 33,
            wait: true,
            entries: vec![
                LoaderEntry { library: s("l.dll"), use_address: true, address: 0x99, search: s("01"), replace: s("02"), nth: 0 },
                LoaderEntry { search: s("01 ??"), replace: s("?? 03"), nth: 5, ..Default::default() },
            ],
        }
        .into(),
        SetFolder {
            variable: s("dossier"),
            contains: s("m.exe"),
            ask: false,
            entries: vec![
                FolderEntry {
                    from: FolderFrom::Registry,
                    path: s("HKLM\\n"),
                    value: s("o"),
                    reg64: true,
                    subfolder: s("p"),
                    ..Default::default()
                },
                FolderEntry { from: FolderFrom::Known, known: KnownFolder::Temp, ..Default::default() },
            ],
        }
        .into(),
    ]
}

#[test]
fn every_form_keeps_its_module() {
    let project = Project { modules: modules(), ..Default::default() };
    assert_eq!((0..MODULE_TITLES.len()).filter(|&i| project.modules.iter().any(|m| m.index() == i)).count(), MODULE_TITLES.len());
    let mut b = Bench::new(&project);
    assert_eq!(b.project().modules, project.modules);
    for i in 0..project.modules.len() {
        b.h.state_mut().row = Some(i);
        b.steps(1);
        b.key(Key::Enter);
        assert!(b.studio().busy(), "module {i} : pas de dialogue");
        // Les listes ouvrent aussi leur première ligne, sans la changer.
        if matches!(i, 1 | 2 | 4 | 17 | 18) {
            b.h.get_all_by_label("Edit").last().unwrap().click();
            b.steps(3);
            b.click(if i == 18 { "OK" } else { "Save" });
        }
        let save = if matches!(i, 5..=9) { "OK" } else { "Save" };
        b.click(save);
        assert!(!b.studio().busy(), "module {i} : toujours ouvert : {}", b.shown());
        assert_eq!(b.project().modules[i], project.modules[i], "module {i}")
    }
    assert!(!b.studio().document.dirty())
}

#[test]
fn every_new_module_opens_and_cancels() {
    let mut b = Bench::new(&Project::default());
    for (i, title) in MODULE_TITLES.iter().enumerate() {
        b.click("Add");
        b.click(title);
        assert_eq!(b.project().modules.len(), i + 1, "{title} : {}", b.shown());
        assert_eq!(b.studio().row, Some(i));
        b.key(Key::Enter);
        assert!(b.studio().busy(), "{title}");
        b.key(Key::Escape);
        assert!(!b.studio().busy(), "{title}")
    }
    for _ in MODULE_TITLES {
        b.key(Key::Delete)
    }
    assert!(b.project().modules.is_empty());
    b.keys(Modifiers::COMMAND, Key::Z);
    assert_eq!(b.project().modules.len(), 1)
}

#[test]
fn script_list() {
    let all: Vec<Module> = ["a", "b", "c"].map(|t| LogMessage { text: s(t), ..Default::default() }.into()).into();
    let mut b = Bench::new(&Project { modules: all.clone(), ..Default::default() });
    let order = |b: &Bench| {
        b.project().modules.iter().map(|m| if let Module::LogMessage(l) = m { l.text.clone() } else { s("?") }).collect::<String>()
    };
    let row = |b: &Bench, i: usize| b.h.get_all_by_role(eframe::egui::Role::ListItem).nth(i).unwrap().rect();
    b.keys(Modifiers::ALT, Key::ArrowDown);
    assert_eq!((order(&b), b.studio().row), (s("bac"), Some(1)));
    let (from, to) = (row(&b, 0).center(), row(&b, 2).center_bottom() - vec2(0.0, 2.0));
    b.drag(from, to);
    assert_eq!((order(&b), b.studio().row), (s("acb"), Some(2)));
    b.click("Remove 1");
    assert_eq!((order(&b), b.studio().row), (s("cb"), Some(1)), "la corbeille ne change pas la ligne choisie");
    // copier, coller
    b.h.event(Event::Copy);
    b.steps(1);
    let copied = b.h.output().platform_output.commands.iter().find_map(|c| match c {
        eframe::egui::OutputCommand::CopyText(t) => Some(t.clone()),
        _ => None,
    });
    b.h.event(Event::Paste(copied.expect("module copié")));
    b.steps(2);
    assert_eq!(order(&b), "cbb");
    b.keys(Modifiers::COMMAND, Key::Z);
    b.keys(Modifiers::COMMAND, Key::Z);
    b.keys(Modifiers::COMMAND, Key::Z);
    b.keys(Modifiers::COMMAND, Key::Z);
    assert_eq!(order(&b), "abc");
    assert!(!b.studio().document.dirty())
}

#[test]
fn jumps_follow_their_target() {
    let log = |t: &str| -> Module { LogMessage { text: s(t), ..Default::default() }.into() };
    let jump = rustine_core::model::Event { when: EventWhen::Any, stop: false, steps: 1, backward: true };
    let mut b = Bench::new(&Project { modules: vec![log("a"), jump.into(), log("c")], ..Default::default() });
    // la place de l'événement, et le texte du module visé
    let aim = |b: &Bench| {
        let all = &b.project().modules;
        all.iter().enumerate().find_map(|(i, m)| {
            let Module::Event(e) = m else { return None };
            match all.get(event_destination(e, i, all.len())) {
                Some(Module::LogMessage(l)) => Some((i, l.text.clone())),
                _ => Some((i, s("fin"))),
            }
        })
    };
    b.h.state_mut().row = Some(1);
    b.steps(1);
    b.keys(Modifiers::ALT, Key::ArrowDown);
    assert_eq!(aim(&b), Some((2, s("a"))), "déplacé, il vise le même module");
    b.h.state_mut().row = Some(0);
    b.steps(1);
    b.key(Key::Enter); // un module ajouté avant la cible
    b.key(Key::Escape);
    b.click("Add");
    b.click("[Log Message]");
    assert_eq!(aim(&b), Some((3, s("a"))));
    b.click("Remove 1");
    assert_eq!(aim(&b).map(|a| a.0), Some(2), "cible enlevée : le module suivant");
    let Module::Event(e) = &b.project().modules[2] else { panic!() };
    assert_eq!((e.steps, e.backward), (2, true))
}

#[test]
fn canvas_editing() {
    let mut b = Bench::new(&Project::default());
    let first = b.project().info.skin.clone();
    // un bloc suit la souris, et revient
    let (from, to) = (b.canvas(200.0, 300.0), b.canvas(200.0, 260.0));
    b.drag(from, to);
    let moved = &b.project().info.skin.info;
    assert!(moved.y < first.info.y - 25 && moved.h == first.info.h, "{moved:?}");
    b.keys(Modifiers::COMMAND, Key::Z);
    assert_eq!(b.project().info.skin, first);
    // la fenêtre s'agrandit par son coin
    let corner = b.canvas(565.0, 497.0);
    b.drag(corner, corner + vec2(60.0, 40.0));
    let s = &b.project().info.skin;
    assert!(s.width > first.width + 50 && s.height > first.height + 30, "{}x{}", s.width, s.height);
    // flèches : une seule étape d'historique
    b.keys(Modifiers::COMMAND, Key::Z);
    let at = b.canvas(200.0, 300.0);
    b.click_at(at);
    b.key(Key::Escape); // la saisie du texte
    b.click_at(b.canvas(470.0, 470.0)); // dans les boutons
    for _ in 0..5 {
        b.key(Key::ArrowUp)
    }
    assert_eq!(b.project().info.skin.buttons.y, first.buttons.y - 5);
    b.keys(Modifiers::COMMAND, Key::Z);
    assert_eq!(b.project().info.skin, first);
    // saisie : auteur, puis Tab vers la date
    let at = b.canvas(300.0, 126.0);
    b.click_at(at);
    b.h.event(eframe::egui::Event::Text(s_("Zoé")));
    b.steps(2);
    b.key(Key::Tab);
    b.h.event(eframe::egui::Event::Text(s_("2026")));
    b.steps(2);
    b.key(Key::Enter);
    assert_eq!((&*b.project().info.author, &*b.project().info.date), ("Zoé", "2026"));
    // Suppr cache un bloc, mais jamais pendant une saisie
    b.click_at(b.canvas(100.0, 110.0));
    b.key(Key::Delete);
    assert!(b.project().info.skin.fields.hidden)
}
/// Clic droit dans un champ : la sélection reste, et la saisie continue.
#[test]
fn text_field_menu() {
    use eframe::egui::{OutputCommand, ViewportCommand};
    let mut b = Bench::new(&Project::default());
    let at = b.canvas(300.0, 126.0);
    let right = |b: &mut Bench| {
        for pressed in [true, false] {
            b.h.event(Event::PointerMoved(at));
            b.h.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE });
            b.steps(2)
        }
        b.steps(2)
    };
    // Choisit une ligne du menu, et rend ce qui est demandé au système.
    let pick = |b: &mut Bench, name: &str| {
        let Some(n) = b.h.query_all_by_label_contains(name).last() else { panic!("pas de « {name} » : {}", b.shown()) };
        let to = n.rect().center();
        b.press(to, true);
        b.h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
        let mut asked = vec![];
        for _ in 0..4 {
            b.steps(1);
            asked.extend(b.h.output().viewport_output.values().flat_map(|v| v.commands.clone()))
        }
        asked
    };
    b.click_at(at);
    b.h.event(Event::Text(s("Zoé")));
    b.steps(2);
    b.keys(Modifiers::COMMAND, Key::A);
    right(&mut b);
    assert!(pick(&mut b, "Ctrl+C").contains(&ViewportCommand::RequestCopy));
    b.h.event(Event::Copy);
    b.steps(1);
    assert!(b.h.output().platform_output.commands.contains(&OutputCommand::CopyText(s("Zoé"))));
    // Échap ferme le menu, pas la saisie
    right(&mut b);
    b.key(Key::Escape);
    assert!(b.h.query_all_by_label_contains("Ctrl+A").next().is_none() && b.studio().document.project.info.author.is_empty());
    b.key(Key::End);
    right(&mut b);
    pick(&mut b, "Ctrl+A");
    right(&mut b);
    assert!(pick(&mut b, "Ctrl+V").contains(&ViewportCommand::RequestPaste));
    b.h.event(Event::Paste(s("Ana")));
    b.steps(2);
    b.key(Key::Enter);
    assert_eq!(b.project().info.author, "Ana")
}
/// Dans un champ ouvert, la souris place le curseur et sélectionne ; elle ne déplace pas le bloc.
#[test]
fn canvas_text_selection() {
    let mut project = Project::default();
    project.info.author = s("abcdefghijklmnopqrstuvwxyz");
    let mut b = Bench::new(&project);
    let skin = b.project().info.skin.clone();
    let at = b.canvas(200.0, 126.0);
    b.click_at(at);
    b.steps(30); // pas un double-clic
    b.drag(at, at + vec2(60.0, 0.0));
    b.h.event(Event::Text(s("_")));
    b.steps(2);
    b.key(Key::Enter);
    let author = &b.project().info.author;
    assert!(author.starts_with('a') && author.contains('_') && author.ends_with('z') && author.len() < 26, "{author}");
    assert_eq!(b.project().info.skin, skin)
}
fn s_(t: &str) -> String {
    t.into()
}

impl Bench {
    fn set_color(&mut self, name: &str, rgb: u32) {
        use eframe::egui::Role;
        self.h.get_by_role_and_label(Role::Button, name).click();
        self.steps(3);
        let hex =
            |n: &egui_kittest::kittest::AccessKitNode<'_>| n.role() == Role::TextInput && n.value().is_some_and(|s| s.starts_with('#'));
        self.h.get_by(hex).click();
        self.steps(2);
        self.keys(Modifiers::COMMAND, Key::A);
        let code = format!("#{rgb:06X}");
        for part in [&code[..4], &code[4..]] {
            self.h.event(Event::Text(s(part)));
            self.steps(2);
        }
        assert_eq!(self.h.get_by(hex).accesskit_node().value(), Some(code), "{name}");
        self.key(Key::Escape);
        assert!(self.h.query_by(hex).is_none(), "{name}");
    }
    fn reset_color(&mut self, name: &str) {
        self.h.get_by_role_and_label(eframe::egui::Role::Button, name).click_secondary();
        self.steps(3)
    }
}

#[test]
fn palette_and_gradient() {
    let mut b = Bench::new(&Project::default());
    let names = ["Accent", "Text", "Labels", "Panels", "Background, top", "Background, bottom"];
    let colors = [0x1183AB, 0x221133, 0x337F02, 0x443399, 0x55AA22, 0x660009];
    for (name, rgb) in names.into_iter().zip(colors) {
        b.set_color(name, rgb);
    }
    let skin = &b.project().info.skin;
    assert_eq!([skin.accent, skin.text, skin.label, skin.panel, skin.top, skin.bottom], colors);
    b.click("Gradient...");
    b.set_color("Color", 0x123456);
    b.click("Add stop");
    b.set_color("Color", 0xABCDEF);
    b.h.get_by_role_and_label(eframe::egui::Role::Row, "100 % #660009 100 %").click();
    b.steps(3);
    b.set_color("Color", 0xBBAACC);
    b.click("Save");
    let skin = &b.project().info.skin;
    assert_eq!([skin.top, skin.stops[0].color, skin.bottom], [0x123456, 0xABCDEF, 0xBBAACC]);
}

#[test]
fn button_icons() {
    use eframe::egui::Role;
    let mut p = Project::default();
    p.info.skin.modern = true;
    let mut b = Bench::new(&p);
    let icons = [("Patch Icon", "←"), ("Restore Icon", "→"), ("About Icon", "↑"), ("Exit Icon", "↓")];
    b.click("Customize buttons...");
    for (name, arrow) in icons {
        b.h.get_by_role_and_label(Role::ComboBox, name).click();
        b.steps(3);
        b.click(arrow);
    }
    b.click("Save");
    b.click("Customize buttons...");
    for (i, (name, arrow)) in icons.into_iter().enumerate() {
        assert_eq!(b.project().info.skin.action(i).icon, arrow);
        assert_eq!(b.h.get_by_role_and_label(Role::ComboBox, name).accesskit_node().value().as_deref(), Some(arrow));
    }
}

#[test]
fn button_and_progress_colors() {
    use rustine_core::skin::AUTO;
    let mut p = Project::default();
    p.info.skin.modern = true;
    let mut b = Bench::new(&p);
    for reset in [false, true] {
        b.click("Customize buttons...");
        for (i, button) in ["Patch", "Restore", "About", "Exit"].into_iter().enumerate() {
            for (j, state) in ["Color", "Hover", "Pressed", "Disabled"].into_iter().enumerate() {
                let name = format!("{button} {state}");
                if reset { b.reset_color(&name) } else { b.set_color(&name, 0xA00000 + (4 * i + j) as u32) }
            }
        }
        b.click("Save");
        let skin = &b.project().info.skin;
        for i in 0..4 {
            let states = skin.states(i);
            let got = [skin.action(i).color, states.hover, states.pressed, states.disabled];
            let expected = [0, 1, 2, 3].map(|j| if reset { AUTO } else { 0xA00000 + 4 * i as u32 + j });
            assert_eq!(got, expected, "bouton {i}");
        }
        b.click("Progress bar...");
        if reset {
            b.reset_color("Fill");
            b.reset_color("Track");
        } else {
            b.set_color("Fill", 0xAABBCC);
            b.set_color("Track", 0x332211);
        }
        b.click("Save");
        let bar = &b.project().info.skin.progress;
        assert_eq!([bar.fill, bar.track], if reset { [AUTO; 2] } else { [0xAABBCC, 0x332211] });
    }
}

#[test]
fn illustrated_presets() {
    use rustine_core::skin::Skin;
    let mut b = Bench::new(&Project::default());
    b.click("Inferno");
    assert!(b.project().info.skin == Skin::preset(5));
    b.click("Overdrive");
    assert!(b.project().info.skin == Skin::preset(7));
    b.click("My skins");
    b.click("Skin gallery...");
    b.click("Sakura");
    b.click("★ Favorite");
    assert_eq!(b.studio().cx.settings.favorites, ["preset:11"]);
    b.click("Apply");
    assert!(b.project().info.skin == Skin::preset(8));
    b.click("Neon");
    assert!(b.project().info.skin == Skin::default());
}

#[test]
fn export_preset_images() {
    use rustine_core::skin::{PRESET_NAMES, Skin, unpack_image};
    let mut b = Bench::new(&Project::default());
    let dir = b.dir.path().to_path_buf();
    let first = dir.join("Rustine-skins");
    std::fs::create_dir(&first).unwrap();
    let edited = first.join("Inferno-logo.png");
    std::fs::write(&edited, b"retouche").unwrap();
    b.answer(&[&dir]);
    b.click("Export preset images...");
    b.wait(|b| b.has("Open folder"));
    b.click("Close");
    assert!(!b.studio().document.dirty());
    assert_eq!(std::fs::read(edited).unwrap(), b"retouche");
    let folder = dir.join("Rustine-skins (2)");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 6);
    for i in [5, 7, 8] {
        let skin = Skin::preset(i);
        for (part, bytes) in [("background", skin.background), ("logo", skin.logo_image)] {
            let file = folder.join(format!("{}-{part}.png", PRESET_NAMES[i]));
            let image = image::open(&file).unwrap().into_rgba8();
            let source = unpack_image(&bytes).unwrap();
            assert_eq!(image.dimensions(), (source.w as u32, source.h as u32));
            for (p, argb) in image.pixels().zip(source.px) {
                let [r, g, b, a] = p.0;
                assert_eq!(u32::from_be_bytes([a, r, g, b]), argb)
            }
        }
    }
    b.answer(&[&folder.join("Inferno-logo.png")]);
    b.click("Logo...");
    assert_eq!(unpack_image(&b.project().info.skin.logo_image), unpack_image(&Skin::preset(5).logo_image));
}

#[test]
fn looks_and_dialogs() {
    let mut b = Bench::new(&Project::default());
    b.click("Industrial");
    assert_eq!(b.project().info.skin.accent, rustine_core::skin::Skin::preset(6).accent, "{}", b.shown());
    let before = b.project().info.skin.clone();
    for name in ["Layers...", "Customize buttons...", "Progress bar...", "Gradient...", "Font library"] {
        b.click(name);
        assert!(b.studio().busy(), "{name}");
        b.steps(3);
        b.key(Key::Escape);
        assert!(!b.studio().busy(), "{name}")
    }
    b.click("Gradient...");
    b.click("Add stop");
    b.click("Save");
    let skin = &b.project().info.skin;
    assert_eq!((skin.stops.len(), skin.stops[0].position), (1, 50));
    b.click("Customize buttons...");
    b.click("Save");
    b.click("Progress bar...");
    b.click("Save");
    b.keys(Modifiers::COMMAND, Key::Z);
    assert_eq!(b.project().info.skin, before, "enregistrer sans rien changer n'ajoute pas d'étape");
    // galerie : enregistrer, classer, appliquer
    let mine = b.dir.path().join("d/skins/mien");
    b.answer(&[&mine]);
    b.click("My skins");
    b.click("Save this look...");
    assert!(mine.with_extension("rustineskin").is_file());
    b.click("Neon");
    b.click("My skins");
    b.click("Skin gallery...");
    b.steps(3);
    b.click("mien");
    b.click("★ Favorite");
    b.click("Apply");
    assert_eq!(b.project().info.skin, before);
    assert_eq!(b.studio().cx.settings.favorites.len(), 1);
    b.click("Try preview");
    b.steps(3);
    b.key(Key::Escape);
    assert!(!b.studio().busy());
    for (menu, name) in [("View", "Keyboard shortcuts..."), ("Info", "About"), ("View", "Welcome"), ("Info", "Preferences...")] {
        b.click(menu);
        let found = b.h.get_all_by_label_contains(name).last().unwrap().rect().center();
        b.click_at(found);
        assert!(b.studio().busy(), "{name}");
        b.key(Key::Escape);
        assert!(!b.studio().busy(), "{name}")
    }
}

#[test]
fn save_open_create_and_quit() {
    let project = Project { modules: vec![LogMessage { text: s("a"), ..Default::default() }.into()], ..Default::default() };
    let mut b = Bench::new(&project);
    let dir = b.dir.path().to_path_buf();
    // fabrication, avec protection
    b.h.state_mut().cx.settings.protect = true;
    let out = dir.join("sortie");
    b.answer(&[&out.with_extension("exe")]);
    b.key(Key::F9);
    b.wait(|b| !b.studio().busy());
    assert!(out.is_file() && out.with_extension("exe").is_file());
    assert_eq!(b.shown().matches("SHA-256  ").count(), 2, "{}", b.shown());
    // de nouveau : demande avant d'écraser
    let stamp = || out.metadata().unwrap().modified().unwrap();
    let old = stamp();
    b.answer(&[&out]);
    b.click("Create Patch");
    assert!(b.studio().busy());
    b.click("No");
    assert!(!b.studio().busy() && stamp() == old);
    // enregistrer sous, sans extension
    b.key(Key::Delete);
    assert!(b.studio().document.dirty());
    b.answer(&[&dir.join("neuf")]);
    b.keys(Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    assert!(!b.studio().document.dirty());
    assert!(dir.join("neuf.rustine").is_file(), "{}", b.shown());
    assert!(read_project(&dir.join("neuf.rustine")).unwrap().modules.is_empty());
    // projet modifié : ouvrir pose la question ; « Cancel » garde tout
    b.click("Industrial");
    b.answer(&[&dir.join("p.rustine")]);
    b.keys(Modifiers::COMMAND, Key::O);
    b.click("Cancel");
    assert!(b.studio().document.dirty());
    b.answer(&[&dir.join("p.rustine")]);
    b.keys(Modifiers::COMMAND, Key::O);
    b.click("Yes");
    assert_eq!(b.project().modules, project.modules);
    assert_eq!(read_project(&dir.join("neuf.rustine")).unwrap().info.skin, rustine_core::skin::Skin::preset(6));
    assert_eq!(b.studio().cx.settings.recent.len(), 2);
    // un fichier illisible est signalé, sans perdre le projet
    std::fs::write(dir.join("faux.rustine"), "{}").unwrap();
    b.answer(&[&dir.join("faux.rustine")]);
    b.keys(Modifiers::COMMAND, Key::O);
    assert!(b.studio().cx.alerting());
    b.key(Key::Enter);
    assert!(!b.studio().cx.alerting());
    assert_eq!(b.project().modules, project.modules);
    // récupération après une coupure
    b.click("Inferno");
    std::thread::sleep(std::time::Duration::from_millis(750));
    b.steps(2);
    assert!(folders(&dir).recovery().is_file());
    let mut again = Bench { h: Bench::harness(Studio::new(folders(&dir), None)), dir: tempfile::tempdir().unwrap() };
    again.steps(3);
    assert!(again.has("Yes"));
    again.click("Yes");
    assert!(again.project().info.skin == rustine_core::skin::Skin::preset(5));
    assert!(again.studio().document.dirty())
}
