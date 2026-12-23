//! Modèle d'un projet : les informations du patch et la liste ordonnée des modules.

use crate::Bytes;
use crate::field::{Element, Field, Reader};
use crate::skin::Skin;
use serde_json::Value;

wire_enum! {
    pub enum AddrMode { File, Va, Rva }
    pub enum TextMode { Replace, InsertBefore, InsertAfter, Delete }
    pub enum RegQuery { KeyExists, KeyMissing, ValueExists, ValueMissing, Equals, Differs, Regex }
    /// Dossiers du système, à leur place sous Windows comme sous Linux.
    pub enum KnownFolder { Home, Config, Data, Documents, Desktop, Downloads, Temp, Programs }
    /// Où va un fichier joint. Path : `path` est le chemin entier ; sinon il part du dossier désigné.
    pub enum Destination { Path, Patcher, Target, Known, Variable, Ask }
    /// Que faire si le fichier est déjà là. Different : écraser seulement si le contenu change.
    pub enum IfExists { Ask, Overwrite, Skip, Rename, Different }
    pub enum EventWhen { Fails, Succeeds, Any }
    pub enum VersionMatch { Exactly, AtLeast, AtMost }
    pub enum WindowsEdition { Any, Desktop, Server }
    pub enum WindowsArch { Any, X64, Arm64 }
    pub enum FolderFrom { Path, Known, Registry }
}

pub const KNOWN_FOLDER_NAMES: [&str; 8] =
    ["Home", "Settings (AppData)", "Local data (LocalAppData)", "Documents", "Desktop", "Downloads", "Temporary files", "Programs"];

/// N'importe quel type de valeur du registre.
pub const ANY_TYPE: u32 = u32::MAX;

model! {
    pub struct PatchInfo {
        caption: String = "Patch".into(), "caption";
        application: String = String::new(), "application";
        url: String = String::new(), "url";
        author: String = String::new(), "author";
        date: String = String::new(), "date";
        release_info: String = String::new(), "releaseInfo";
        about: String = String::new(), "about";
        scroll_text: String = String::new(), "scrollText";
        admin: bool = false, "admin";
        /// Sans fenêtre : le script s'exécute tout de suite, les arguments vont au programme de [Loader].
        loader: bool = false, "loader";
        /// Image choisie dans le studio.
        icon_path: String = String::new(), "iconPath";
        /// Fichier .ico ; vide : icône par défaut. Dans un patch Linux : 48x48 pixels 0xAARRGGBB.
        icon: Bytes = Bytes::new(), "icon";
        music_path: String = String::new(), "musicPath";
        /// Module .xm / .mod / .s3m embarqué ; vide : pas de musique.
        music: Bytes = Bytes::new(), "music";
        skin: Skin = Skin::default(), "skin";
    }

    pub struct OffsetEntry {
        offset: u64 = 0, "offset";
        old_byte: u8 = 0, "old";
        new_byte: u8 = 0, "new";
    }
    pub struct OffsetPatch {
        target: String = String::new(), "target";
        /// 0 : pas de contrôle.
        old_size: u64 = 0, "oldSize";
        /// 0 : taille inchangée.
        new_size: u64 = 0, "newSize";
        check_crc: bool = false, "checkCrc";
        crc: u32 = 0, "crc";
        mode: AddrMode = AddrMode::File, "mode";
        skip_old_bytes: bool = false, "skipOldBytes";
        keep_time: bool = false, "keepTime";
        try_used: bool = false, "tryUsed";
        fix_checksum: bool = false, "fixChecksum";
        entries: Vec<OffsetEntry> = vec![], "entries";
    }
    pub struct SnrEntry {
        /// « AB ?? EF »
        search: String = String::new(), "search";
        replace: String = String::new(), "replace";
        /// 0 : toutes les occurrences, sinon seulement la n-ième.
        nth: u32 = 0, "match";
        comment: String = String::new(), "comment";
    }
    pub struct SnrPatch {
        target: String = String::new(), "target";
        keep_time: bool = false, "keepTime";
        try_used: bool = false, "tryUsed";
        fix_checksum: bool = false, "fixChecksum";
        entries: Vec<SnrEntry> = vec![], "entries";
    }
    pub struct TextEntry {
        find: String = String::new(), "find";
        replace: String = String::new(), "replace";
        mode: TextMode = TextMode::Replace, "mode";
        case_sensitive: bool = true, "caseSensitive";
        whole_word: bool = false, "wholeWord";
        find_env: bool = false, "findEnv";
        replace_env: bool = false, "replaceEnv";
        single_wildcard: bool = false, "singleWildcard";
        multi_wildcard: bool = false, "multiWildcard";
        regex: bool = false, "regex";
        /// `replace` est alors la question posée à l'utilisateur.
        user_input: bool = false, "userInput";
    }
    pub struct TextPatch {
        target: String = String::new(), "target";
        keep_time: bool = false, "keepTime";
        try_used: bool = false, "tryUsed";
        entries: Vec<TextEntry> = vec![], "entries";
    }
    pub struct RegistryPatch {
        text: String = "REGEDIT4\n\n".into(), "text";
        resolve_env: bool = false, "resolveEnv";
        reg64: bool = true, "reg64";
    }
    pub struct RegistryPathEntry {
        variable: String = String::new(), "variable";
        key: String = String::new(), "key";
        value: String = String::new(), "value";
        trim: bool = false, "trim";
    }
    pub struct RegistryPaths {
        reg64: bool = true, "reg64";
        entries: Vec<RegistryPathEntry> = vec![], "entries";
    }
    pub struct RegistryCheck {
        key: String = String::new(), "key";
        value: String = String::new(), "value";
        /// REG_* ou ANY_TYPE.
        kind: u32 = ANY_TYPE, "type";
        query: RegQuery = RegQuery::Equals, "query";
        expected: String = String::new(), "expected";
        case_sensitive: bool = false, "caseSensitive";
        single_wildcard: bool = false, "singleWildcard";
        multi_wildcard: bool = false, "multiWildcard";
        reg64: bool = true, "reg64";
    }
    pub struct FileCheck {
        target: String = String::new(), "target";
        exists: bool = true, "exists";
        writable: bool = false, "writable";
        check_size: bool = false, "checkSize";
        size: u64 = 0, "size";
        check_crc: bool = false, "checkCrc";
        crc: u32 = 0, "crc";
        check_md5: bool = false, "checkMd5";
        md5: String = String::new(), "md5";
        check_pattern: bool = false, "checkPattern";
        pattern: String = String::new(), "pattern";
        at_offset: bool = false, "atOffset";
        offset: u64 = 0, "offset";
    }
    pub struct FileAttributes {
        // Windows, sauf readonly
        hidden: bool = false, "hidden";
        readonly: bool = false, "readonly";
        system: bool = false, "system";
        compressed: bool = false, "compressed";
        archive: bool = false, "archive";
        /// Linux
        executable: bool = false, "executable";
    }
    pub struct AttachedFile {
        path: String = String::new(), "path";
        data: Bytes = Bytes::new(), "data";
        attributes: FileAttributes = FileAttributes::default(), "attributes";
        select_path: bool = false, "selectPath";
        /// L'ancienne case, toujours écrite pour les versions précédentes : voir `rule()`.
        overwrite: bool = false, "overwrite";
        execute: bool = false, "execute";
        wait: bool = false, "wait";
        delete_after: bool = false, "deleteAfter";
        parameters: String = String::new(), "parameters";
        to: Destination = Destination::Path, "to" since 7;
        /// Target : la cible voisine ; Variable : son nom, sans les %.
        base: String = String::new(), "base" since 7;
        known: KnownFolder = KnownFolder::Config, "known" since 7;
        if_exists: IfExists = IfExists::Ask, "ifExists" since 7;
    }
    pub struct Event {
        when: EventWhen = EventWhen::Fails, "when";
        /// Sinon : sauter de `steps` modules à partir de l'événement.
        stop: bool = true, "stop";
        steps: u32 = 1, "steps";
        backward: bool = false, "backward";
    }
    pub struct DeleteFile {
        target: String = String::new(), "target";
    }
    pub struct MoveFile {
        source: String = String::new(), "source";
        /// Fichier, ou dossier.
        destination: String = String::new(), "destination";
        overwrite: bool = false, "overwrite";
    }
    /// Lit les dates d'un fichier sous un nom, ou les écrit sur un autre.
    pub struct FileTime {
        target: String = String::new(), "target";
        variable: String = String::new(), "variable";
        write: bool = false, "write";
        created: bool = true, "created";
        accessed: bool = true, "accessed";
        modified: bool = true, "modified";
    }
    /// À chaque passage, le fichier suivant ; échoue quand il n'y en a plus.
    pub struct FindNextFile {
        folder: String = String::new(), "folder";
        name: String = "*.exe".into(), "name";
        variable: String = "found_file".into(), "variable";
        subfolders: bool = false, "subfolders";
    }
    pub struct LogMessage {
        text: String = String::new(), "text";
        resolve_env: bool = true, "resolveEnv";
    }
    pub struct WindowsCheck {
        version: VersionMatch = VersionMatch::AtLeast, "match";
        /// Premier build de la version, voir WINDOWS_VERSIONS.
        build: u32 = 10240, "build";
        edition: WindowsEdition = WindowsEdition::Any, "edition";
        arch: WindowsArch = WindowsArch::Any, "arch";
    }
    pub struct LoaderEntry {
        /// Vide : le programme ; sinon une de ses bibliothèques (jokers permis).
        library: String = String::new(), "library";
        use_address: bool = false, "useAddress";
        /// RVA
        address: u64 = 0, "address";
        /// À une adresse : octets attendus (vide : pas de contrôle).
        search: String = String::new(), "search";
        replace: String = String::new(), "replace";
        nth: u32 = 0, "match";
    }
    /// Lance un programme et modifie sa mémoire, le fichier reste intact.
    pub struct Loader {
        target: String = String::new(), "target";
        parameters: String = String::new(), "parameters";
        /// Secondes : un programme compressé se décompresse d'abord.
        timeout: u32 = 10, "timeout";
        /// Attendre la fin du programme.
        wait: bool = false, "wait";
        entries: Vec<LoaderEntry> = vec![], "entries";
    }
    pub struct FolderEntry {
        from: FolderFrom = FolderFrom::Path, "from";
        /// Path : dossier, ou fichier dont on prend le dossier ; Registry : clé.
        path: String = String::new(), "path";
        /// Registry : nom de la valeur, qui contient un dossier ou un fichier.
        value: String = String::new(), "value";
        reg64: bool = false, "reg64";
        known: KnownFolder = KnownFolder::Programs, "known";
        /// Ajouté au dossier trouvé.
        subfolder: String = String::new(), "subfolder";
    }
    /// Dossier de destination : la première piste valable est gardée dans une variable.
    pub struct SetFolder {
        variable: String = "folder".into(), "variable";
        entries: Vec<FolderEntry> = vec![], "entries";
        /// Fichier ou dossier que le bon dossier contient ; vide : pas de contrôle.
        contains: String = String::new(), "contains";
        /// Rien trouvé : demander à l'utilisateur.
        ask: bool = true, "ask";
    }
    pub struct FolderFile {
        /// À partir du dossier joint, avec des « / ».
        path: String = String::new(), "path";
        data: Bytes = Bytes::new(), "data";
        executable: bool = false, "executable";
    }
    /// Dossier joint, avec son arborescence.
    pub struct AttachedFolder {
        /// Dossier de destination ; vide : directement dans le dossier désigné par `to`.
        path: String = String::new(), "path";
        to: Destination = Destination::Patcher, "to";
        base: String = String::new(), "base";
        known: KnownFolder = KnownFolder::Config, "known";
        if_exists: IfExists = IfExists::Ask, "ifExists";
        files: Vec<FolderFile> = vec![], "files";
        empty_folders: Vec<String> = vec![], "emptyFolders";
    }
}

impl AttachedFile {
    pub fn rule(&self) -> IfExists {
        if self.if_exists == IfExists::Ask && self.overwrite { IfExists::Overwrite } else { self.if_exists }
    }
}

/// Premier numéro de build de chaque version, dans l'ordre.
pub const WINDOWS_VERSIONS: [(&str, u32); 5] = [
    ("Windows 7 / Server 2008 R2", 7600),
    ("Windows 8 / Server 2012", 9200),
    ("Windows 8.1 / Server 2012 R2", 9600),
    ("Windows 10 / Server 2016 - 2022", 10240),
    ("Windows 11 / Server 2025", 22000),
];

macro_rules! modules {
    ($($name:ident, $key:literal, $title:literal;)*) => {
        /// L'ordre fixe l'identifiant binaire : n'ajouter qu'à la fin.
        #[derive(Clone, Debug, PartialEq)]
        pub enum Module { $($name($name),)* }
        $(impl From<$name> for Module { fn from(m: $name) -> Self { Module::$name(m) } })*

        /// Identifiants dans les projets JSON.
        pub const MODULE_KEYS: &[&str] = &[$($key),*];
        pub const MODULE_TITLES: &[&str] = &[$($title),*];
        const MODULE_MAKERS: &[fn() -> Module] = &[$(|| Module::$name($name::default())),*];

        impl Module {
            pub fn index(&self) -> usize {
                let mut i = 0;
                $(if let Module::$name(_) = self { return i } i += 1;)*
                i
            }
            fn write_fields(&self, out: &mut Vec<u8>) { match self { $(Module::$name(m) => m.write(out),)* } }
            fn read_fields(&mut self, r: &mut Reader) { match self { $(Module::$name(m) => *m = Field::read(r),)* } }
            fn fields_json(&self) -> Value { match self { $(Module::$name(m) => m.to_json(),)* } }
            fn set_fields_json(&mut self, v: &Value) { match self { $(Module::$name(m) => m.set_json(v),)* } }
        }
    };
}
modules! {
    RegistryPaths, "registryPaths", "[Get Registry Paths]";
    RegistryCheck, "registryCheck", "[Registry Check]";
    RegistryPatch, "registryPatch", "[Registry Patch]";
    OffsetPatch, "offsetPatch", "[Offset Patch]";
    SnrPatch, "searchReplace", "[Search & Replace Patch]";
    TextPatch, "textPatch", "[Text Patch]";
    FileCheck, "fileCheck", "[File Check]";
    AttachedFile, "attachedFile", "[Attached File]";
    Event, "event", "[Event]";
    DeleteFile, "deleteFile", "[Delete File]";
    MoveFile, "moveFile", "[Move File]";
    FileTime, "fileTime", "[File Time]";
    FindNextFile, "findNextFile", "[Find Next File]";
    LogMessage, "logMessage", "[Log Message]";
    WindowsCheck, "windowsCheck", "[Check Windows Version]";
    Loader, "loader", "[Loader]";
    SetFolder, "setFolder", "[Set Folder]";
    AttachedFolder, "attachedFolder", "[Attached Folder]";
}

impl Module {
    /// Le module numéro `index`, avec ses valeurs par défaut.
    pub fn new(index: usize) -> Option<Self> {
        MODULE_MAKERS.get(index).map(|make| make())
    }
    pub fn title(&self) -> &'static str {
        MODULE_TITLES[self.index()]
    }
    /// Sans résultat : [Event] regarde alors le module d'avant.
    pub fn neutral(&self) -> bool {
        matches!(self, Module::LogMessage(_))
    }
    pub fn to_json(&self) -> Value {
        let mut v = self.fields_json();
        v["module"] = MODULE_KEYS[self.index()].into();
        v
    }
    pub fn from_json(v: &Value) -> Option<Self> {
        let key = v.get("module")?.as_str()?;
        let mut m = Self::new(MODULE_KEYS.iter().position(|k| *k == key)?)?;
        m.set_fields_json(v);
        Some(m)
    }
}
impl Default for Module {
    fn default() -> Self {
        Module::RegistryPaths(RegistryPaths::default())
    }
}
impl Field for Module {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(self.index() as u8);
        self.write_fields(out);
    }
    fn read(r: &mut Reader) -> Self {
        let i = r.num(1) as usize;
        match Self::new(i).filter(|_| r.ok) {
            Some(mut m) => {
                m.read_fields(r);
                m
            }
            None => {
                r.ok = false;
                Self::default()
            }
        }
    }
    fn to_json(&self) -> Value {
        Module::to_json(self)
    }
    fn set_json(&mut self, v: &Value) {
        if let Some(m) = Self::from_json(v) {
            *self = m
        }
    }
}
impl Element for Module {}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub info: PatchInfo,
    pub modules: Vec<Module>,
}

/// Indice du module exécuté après un événement ; borné à [0, count] (count : fin du patch).
pub fn event_destination(e: &Event, at: usize, count: usize) -> usize {
    if e.stop {
        count
    } else if e.backward {
        at.saturating_sub(e.steps as usize)
    } else {
        at.saturating_add(e.steps as usize).min(count)
    }
}

/// Les sauts tiennent à leur cible, pas à un nombre de pas : avant de changer la liste on note où mène chaque
/// événement, puis [`keep_jumps`] recompte les pas. `None` : le module ne saute pas.
pub fn jump_targets(modules: &[Module]) -> Vec<Option<usize>> {
    let at = |(i, m): (usize, &Module)| match m {
        Module::Event(e) if !e.stop => Some(event_destination(e, i, modules.len())),
        _ => None,
    };
    modules.iter().enumerate().map(at).collect()
}

pub fn set_jump(e: &mut Event, at: usize, to: usize) {
    (e.stop, e.backward) = (false, to < at);
    e.steps = at.abs_diff(to) as u32
}

/// `origin[i]` : la place qu'avait le module i dans l'ancienne liste, `None` s'il est nouveau. Une cible enlevée
/// laisse sa place au module suivant ; la fin du patch reste la fin.
pub fn keep_jumps(modules: &mut [Module], targets: &[Option<usize>], origin: &[Option<usize>]) {
    let mut place = vec![None; targets.len()];
    for (i, o) in origin.iter().enumerate() {
        if let Some(o) = *o {
            place[o] = Some(i)
        }
    }
    let count = modules.len();
    for (i, m) in modules.iter_mut().enumerate() {
        let (Module::Event(e), Some(target)) = (m, origin[i].and_then(|o| targets[o])) else { continue };
        let to = place[target.min(place.len())..].iter().find_map(|p| *p).unwrap_or(count);
        set_jump(e, i, if to == i { i + 1 } else { to }) // sur lui-même, il tournerait sans fin
    }
}

/// Ramène au début ou à la fin du script un saut qui en sortait : un projet ancien, ou écrit à la main.
pub fn clamp_jumps(modules: &mut [Module]) {
    let count = modules.len();
    for (i, m) in modules.iter_mut().enumerate() {
        if let Module::Event(e) = m
            && !e.stop
        {
            e.steps = i.abs_diff(event_destination(e, i, count)) as u32
        }
    }
}

/// Ce que le contrôle d'un projet trouve dans ses sauts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flow {
    /// Événements atteints alors qu'aucun module n'a encore donné de résultat : leur condition ne varie pas.
    pub blind: Vec<usize>,
    /// Sauts en arrière dont le script ne sort plus : après eux, la fin n'est plus atteignable.
    pub endless: Vec<usize>,
}

/// Parcourt tous les chemins du script, comme le moteur : un module réussit ou échoue, et avant le premier
/// résultat un événement voit une réussite.
pub fn flow(modules: &[Module]) -> Flow {
    let count = modules.len();
    // un état : (module, un résultat est connu) ; `count` est la fin du script
    let id = |i: usize, known: bool| i * 2 + known as usize;
    let next = |s: usize| -> (Option<usize>, Option<usize>) {
        let (i, known) = (s / 2, s % 2 == 1);
        match modules.get(i) {
            None => (None, None),
            Some(Module::Event(e)) => {
                let hit = e.when == EventWhen::Any || known || e.when == EventWhen::Succeeds;
                let miss = e.when != EventWhen::Any && (known || e.when == EventWhen::Fails);
                (hit.then(|| id(event_destination(e, i, count), known)), miss.then(|| id(i + 1, known)))
            }
            Some(m) => (None, Some(id(i + 1, known || !m.neutral()))),
        }
    };
    let mut reached = vec![false; (count + 1) * 2];
    let mut todo = vec![id(0, false)];
    while let Some(s) = todo.pop() {
        if !std::mem::replace(&mut reached[s], true) {
            let (hit, miss) = next(s);
            todo.extend(hit.into_iter().chain(miss))
        }
    }
    // de quels états la fin reste atteignable
    let mut leaves: Vec<bool> = (0..reached.len()).map(|s| s / 2 == count).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for s in (0..count * 2).rev() {
            let (hit, miss) = next(s);
            if !leaves[s] && hit.into_iter().chain(miss).any(|n| leaves[n]) {
                (leaves[s], changed) = (true, true)
            }
        }
    }
    let mut f = Flow::default();
    for i in 0..count {
        if !matches!(modules[i], Module::Event(_)) {
            continue;
        }
        if reached[id(i, false)] {
            f.blind.push(i)
        }
        let trapped = |s: usize| reached[s] && next(s).0.is_some_and(|to| to / 2 <= i && !leaves[to]);
        if trapped(id(i, false)) || trapped(id(i, true)) {
            f.endless.push(i)
        }
    }
    f
}
