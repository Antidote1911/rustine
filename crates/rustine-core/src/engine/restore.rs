//! Restauration. Un échec d'écriture ou une annulation remet tout comme avant.

use super::files::{backup_name, conforms};
use super::*;

struct Added<'a> {
    path: PathBuf,
    data: &'a Bytes,
    /// Contenu avant la restauration ; `None` : absent.
    before: Option<Bytes>,
    /// À la place d'un fichier déplacé avant lui.
    replaced: bool,
}

#[derive(Default)]
struct Restoring<'a> {
    done: BTreeSet<PathBuf>,
    /// Absents avant la restauration.
    recreated: BTreeSet<PathBuf>,
    /// Absents mais sauvegardés : peut-être déplacés ensuite.
    missing: BTreeSet<PathBuf>,
    /// Sources des déplacements déjà lus dans le script.
    moved_away: BTreeSet<PathBuf>,
    /// Ajoutés par le patch, puis changés par lui : à enlever une fois le reste restauré.
    added: Vec<Added<'a>>,
    /// [Find Next File] : tous les fichiers possibles, par variable.
    found: BTreeMap<String, Vec<PathBuf>>,
    moves: Vec<(PathBuf, PathBuf)>,
}

fn aside_name(p: &Path) -> PathBuf {
    let name = |i| paths::appended(p, &if i == 1 { ASIDE.into() } else { format!("{ASIDE}{i}") });
    (1usize..).map(name).find(|q| !paths::present(q)).expect("suite infinie")
}

impl<'a> Engine<'a> {
    /// Échec qui annule toute la restauration.
    fn breaks(&mut self, text: String) -> bool {
        self.broken = true;
        self.fail(text)
    }

    /// La sauvegarde la plus récente : une plus ancienne peut venir d'une autre version du programme.
    pub(super) fn latest_backup(&self, p: &Path) -> Option<PathBuf> {
        let all = (1..1000).map(|i| backup_name(p, i)).take_while(|b| b.is_file());
        all.filter(|b| self.spent.is_empty() || !self.spent.contains(&paths::canonical_or(b))).last()
    }

    fn make_writable(&mut self, p: &Path) -> bool {
        let Ok(before) = p.metadata().map(|m| m.permissions()) else { return true };
        #[cfg(unix)]
        let writable = std::os::unix::fs::PermissionsExt::mode(&before) & 0o200 != 0;
        #[cfg(not(unix))]
        let writable = !before.readonly();
        if writable {
            return true;
        }
        if !add_write(p) {
            return false;
        }
        let p = p.to_path_buf();
        self.undo.push(Box::new(move || std::fs::set_permissions(p, before).is_ok()));
        true
    }

    /// Enlève un fichier, annulable.
    fn set_aside(&mut self, p: &Path) -> bool {
        if cfg!(windows) {
            // Un programme lancé peut être renommé, mais pas effacé : le savoir avant de valider.
            self.make_writable(p);
            if std::fs::OpenOptions::new().read(true).write(true).open(p).is_err() {
                return false;
            }
        }
        let q = aside_name(p);
        if std::fs::rename(p, &q).is_err() {
            return false;
        }
        self.aside.push(q.clone());
        let p = p.to_path_buf();
        self.undo.push(Box::new(move || std::fs::rename(q, p).is_ok()));
        true
    }

    fn roll_back(&mut self) {
        let mut ok = true;
        while let Some(step) = self.undo.pop() {
            ok &= step()
        }
        for q in std::mem::take(&mut self.aside).iter().filter(|q| q.exists()) {
            self.fail(msg!("Can't put back a file, its content is kept in {1}", q.display()));
        }
        self.spent.clear();
        self.ledgers.clear();
        self.undone = ok;
        if ok {
            self.info(msg!("The restore failed: every file was put back as it was before."))
        } else {
            self.fail(msg!("The restore failed, and some files could not be put back."));
        }
    }

    fn commit(&mut self) -> bool {
        self.undo.clear();
        let mut ok = true;
        for p in std::mem::take(&mut self.spent).into_iter().chain(std::mem::take(&mut self.aside)) {
            if std::fs::remove_file(&p).is_err() && p.exists() {
                ok = self.fail(msg!("Can't delete {1}", p.display()))
            }
        }
        ok
    }

    /// Restaure la cible d'un module. `optional` : sans sauvegarde, il n'y a rien à faire.
    fn restore_target(&mut self, name: &str, used: bool, optional: bool, state: &mut Restoring<'a>) -> bool {
        let mut p = self.resolve(name);
        let gone = !has_wildcard(name) && !p.exists() && self.latest_backup(&p).is_some(); // supprimé ou déplacé par le patch
        if optional && !p.exists() {
            // un vieux .bak sans son fichier n'est pas forcément à nous : voir undo_move
            if gone {
                state.missing.insert(paths::canonical_or(&p));
            }
            return true;
        }
        if !gone && !optional {
            match self.locate(name, true) {
                Some(l) => p = l,
                None => return false,
            }
        }
        self.located.insert(self.expand(name), p.clone());
        self.restore_file(&p, None, used, optional, state)
    }

    /// `added` : le contenu, si le patch a ajouté ce fichier.
    fn restore_file(&mut self, p: &Path, added: Option<&Bytes>, used: bool, optional: bool, state: &mut Restoring<'a>) -> bool {
        let p = paths::canonical_or(p);
        if !state.done.insert(p.clone()) {
            return true;
        }
        let name = paths::file_name(&p);
        let Some(bak) = self.latest_backup(&p) else {
            if optional {
                return true;
            }
            let Some(added) = added else { return self.fail(msg!("No backup found for {1}", name)) };
            if !p.exists() {
                return true;
            }
            if payload::read_file(&p).as_ref() != Some(added) {
                return self.fail(msg!("Changed since the patch, not removed: {1}", name));
            }
            if !self.set_aside(&p) {
                return self.breaks(msg!("Can't delete {1}", name));
            }
            self.good(msg!("Removed: {1}", name));
            return true;
        };
        if !p.exists() {
            state.recreated.insert(p.clone());
        }
        let Some(data) = payload::read_file(&bak) else { return self.breaks(msg!("Can't read {1}", paths::file_name(&bak))) };
        let time = modified(&bak);
        let tmp = paths::appended(&p, TEMPORARY);
        let _ = std::fs::remove_file(&tmp);
        if let Err(e) = self.put_back(&p, &tmp, &data, used) {
            let _ = std::fs::remove_file(&tmp);
            return self.breaks(msg!("Can't restore {1}: {2}", name, e));
        }
        set_modified(&p, time);
        self.spent.insert(paths::canonical_or(&bak));
        self.set_last(&p);
        self.good(msg!("Restored: {1}", name));
        true
    }

    fn put_back(&mut self, p: &Path, tmp: &Path, data: &[u8], used: bool) -> Result<(), String> {
        let denied = || msg!("access denied or disk full");
        if !p.exists() {
            if !payload::write_file(tmp, data) || std::fs::rename(tmp, p).is_err() {
                return Err(denied());
            }
            self.host.adopt(p);
            let p = p.to_path_buf();
            self.undo.push(Box::new(move || std::fs::remove_file(p).is_ok()));
            return Ok(());
        }
        let old = modified(p); // la version du patch, pour pouvoir y revenir
        let copy = aside_name(p);
        if std::fs::copy(p, &copy).is_err() {
            let _ = std::fs::remove_file(&copy);
            return Err(denied());
        }
        set_modified(&copy, old);
        self.make_writable(p);
        add_write(&copy);
        let written = if payload::write_file(tmp, data) { self.host.replace_file(tmp, p, used) } else { Err(denied()) };
        if let Err(e) = written {
            let _ = std::fs::remove_file(&copy);
            return Err(if e.is_empty() { denied() } else { e });
        }
        self.aside.push(copy.clone());
        let (host, p) = (self.host, p.to_path_buf());
        self.undo.push(Box::new(move || host.replace_file(&copy, &p, true).is_ok()));
        Ok(())
    }

    /// Un [File Check] réussi a pu désigner %rustine_last_path% ou une cible : on le refait sur le contenu d'avant le patch.
    fn recheck(&mut self, m: &FileCheck) {
        let mut p = self.find(&m.target);
        if p.is_none() && !has_wildcard(&m.target) {
            p = Some(self.resolve(&m.target)).filter(|p| self.latest_backup(p).is_some()) // supprimé ou déplacé ensuite
        } else if p.is_none() {
            // L'utilisateur l'avait choisi : ne le redemander que si un module en dépend.
            let uses_last = |s: &str| lower(s).contains("%rustine_last_");
            let needed = self.project.modules.iter().any(|other| match other {
                Module::AttachedFile(a) => (a.to == Destination::Target && a.base == m.target) || uses_last(&a.path) || uses_last(&a.base),
                Module::AttachedFolder(a) => {
                    (a.to == Destination::Target && a.base == m.target) || uses_last(&a.path) || uses_last(&a.base)
                }
                other => uses_last(&other.to_json().to_string()),
            });
            if needed {
                p = self.locate(&m.target, true)
            }
        }
        let Some(p) = p else { return };
        let data = payload::read_file(self.latest_backup(&p).as_ref().unwrap_or(&p));
        if data.is_some_and(|d| conforms(m, &d).is_ok()) {
            self.located.insert(self.expand(&m.target), p.clone());
            self.set_last(&p);
        }
    }

    /// Une cible qui dépend d'un fichier trouvé est restaurée pour chacun d'eux (`true` est alors donné à `f`).
    fn each(&mut self, name: &str, state: &mut Restoring<'a>, f: &mut dyn FnMut(&mut Self, &mut Restoring<'a>, bool) -> bool) -> bool {
        let name = lower(name);
        let found = state.found.iter().find(|(variable, _)| name.contains(&format!("%{variable}%")));
        let Some((variable, files)) = found.map(|(v, f)| (v.clone(), f.clone())) else { return f(self, state, false) };
        let mut ok = true;
        for (k, file) in files.iter().enumerate() {
            if self.broken {
                break;
            }
            self.progress(k as f64 / files.len() as f64, &paths::file_name(file));
            self.vars.insert(variable.clone(), paths::text(file));
            ok &= f(self, state, true);
        }
        ok
    }

    /// Remet les fichiers modifiés dans leur état d'avant le dernier patch, à partir des sauvegardes .bak (retirées
    /// ensuite), et enlève les fichiers ajoutés s'ils n'ont pas changé. Faux si quelque chose n'a pas pu l'être :
    /// ce qui ne se restaure pas (sauvegarde absente, fichier modifié depuis, registre) est laissé tel quel.
    pub fn restore(&mut self) -> bool {
        let ok = self.restore_modules();
        if ok && !self.answers.is_empty() {
            let mut all = self.load_installs();
            let before = all.len();
            all.retain(|i| !self.answers.iter().all(|(q, p)| i.get(q) == Some(p))); // restaurée : à oublier
            if all.len() != before {
                self.save_installs(&all)
            }
        }
        ok
    }

    fn restore_modules(&mut self) -> bool {
        if self.opt.simulate {
            return self.fail(msg!("Restore can't be simulated."));
        }
        self.restoring = true;
        (self.broken, self.undone) = (false, false);
        self.vars.insert("rustine_cmd_var".into(), self.opt.cmd_var.clone());
        let mut state = Restoring::default();
        let mut ok = true;
        for (i, m) in self.project.modules.iter().enumerate() {
            if self.cancelled() {
                self.breaks(msg!("Cancelled."));
            }
            if self.broken {
                break;
            }
            self.begin(i, m);
            ok &= self.restore_module(i, m, &mut state);
        }
        // Un fichier ajouté à la place d'un autre, déplacé avant lui, doit partir avant le retour de celui-ci.
        ok &= self.finish(true, &mut state);
        for (from, to) in std::mem::take(&mut state.moves).into_iter().rev() {
            if self.broken {
                break;
            }
            self.touched.insert(paths::canonical_or(&paths::parent(&to)));
            ok &= self.undo_move(&from, &to, &mut state);
        }
        ok &= self.finish(false, &mut state);
        if self.broken {
            self.roll_back();
            self.host.progress(1.0, "");
            return false;
        }
        ok &= self.commit();
        self.remove_folders(ok);
        self.host.progress(1.0, "");
        ok
    }

    fn restore_module(&mut self, index: usize, m: &'a Module, state: &mut Restoring<'a>) -> bool {
        // [Attached File], [Attached Folder] : la destination peut dépendre d'un fichier trouvé.
        let depends =
            |to, path: &str, base: &str| if to == Destination::Variable { format!("{path}%{base}%") } else { format!("{path}{base}") };
        let mut target = |e: &mut Self, name: &'a str, used| e.each(name, state, &mut |e, s, many| e.restore_target(name, used, many, s));
        match m {
            Module::OffsetPatch(m) => target(self, &m.target, m.try_used),
            Module::SnrPatch(m) => target(self, &m.target, m.try_used),
            Module::TextPatch(m) => target(self, &m.target, m.try_used),
            Module::RegistryPaths(m) => {
                if self.host.registry() {
                    self.registry_paths(m); // les chemins des modules suivants en dépendent
                }
                true
            }
            Module::RegistryPatch(_) => !self.host.registry() || self.fail(msg!("Registry changes can't be restored.")),
            Module::AttachedFile(m) if m.select_path && m.to == Destination::Path => {
                let Some(chosen) = self.recalled(&format!("export {index}")) else {
                    return self.fail(msg!("Exported to a folder you chose, remove it yourself: {1}", m.path));
                };
                let p = PathBuf::from(chosen);
                self.exports.insert(paths::canonical_or(&p));
                self.uninstall(&p, &m.data, IfExists::Overwrite, state)
            }
            Module::AttachedFile(m) => self.each(&depends(m.to, &m.path, &m.base), state, &mut |e, s, _| {
                e.destination(&m.path, m.to, &m.base, m.known).is_some_and(|p| e.uninstall(&p, &m.data, m.rule(), s))
            }),
            Module::AttachedFolder(m) => self.each(&depends(m.to, &m.path, &m.base), state, &mut |e, s, _| {
                let Some(root) = e.destination(&m.path, m.to, &m.base, m.known) else { return false };
                e.touched.insert(paths::canonical_or(&root));
                for f in m.empty_folders.iter().filter(|f| paths::inside(f)) {
                    e.touched.insert(paths::canonical_or(&root.join(f)));
                }
                let mut all = true;
                for (k, f) in m.files.iter().enumerate() {
                    if e.broken {
                        break;
                    }
                    e.progress(k as f64 / m.files.len() as f64, &f.path);
                    if paths::inside(&f.path) {
                        all &= e.uninstall(&root.join(&f.path), &f.data, m.if_exists, s)
                    }
                }
                all
            }),
            Module::FileCheck(m) => {
                self.recheck(m);
                true
            }
            Module::SetFolder(m) => {
                self.set_folder(m); // sans dossier, les fichiers qui en dépendent signaleront l'échec
                true
            }
            Module::DeleteFile(m) => self.each(&m.target, state, &mut |e, s, many| {
                let p = e.resolve(&m.target);
                if p.exists() {
                    return true; // pas supprimé, ou déjà restauré
                }
                if e.latest_backup(&p).is_none() {
                    return many || e.fail(msg!("No backup found for {1}", e.expand(&m.target)));
                }
                e.restore_target(&m.target, false, false, s)
            }),
            Module::MoveFile(m) => {
                let names = lower(&format!("{}{}", m.source, m.destination));
                if state.found.keys().any(|v| names.contains(&format!("%{v}%"))) {
                    return self.fail(msg!("Files moved in a loop can't be moved back: {1}", m.source));
                }
                let from = self.resolve(&m.source);
                let to = self.move_destination(m, &from);
                self.set_last(&to);
                state.moved_away.insert(paths::canonical_or(&from));
                state.moves.push((from, to));
                true
            }
            Module::FindNextFile(m) => {
                let files = self.list_files(m, true);
                state.found.insert(lower(&m.variable), files);
                true
            }
            _ => true,
        }
    }

    fn undo_move(&mut self, from: &Path, to: &Path, state: &mut Restoring<'a>) -> bool {
        let moved = to.is_file();
        let name = paths::file_name(to);
        if from.exists() {
            // Modifié puis déplacé : l'original vient d'être recréé à sa place, `to` n'en est que la version modifiée.
            if !moved || !state.recreated.contains(&paths::canonical_or(from)) {
                return true;
            }
            if !self.set_aside(to) {
                return self.breaks(msg!("Can't delete {1}", name));
            }
        } else if !moved {
            return self.fail(msg!("File not found: {1}", to.display()));
        } else if std::fs::rename(to, from).is_ok() {
            let (from, to) = (from.to_path_buf(), to.to_path_buf());
            self.undo.push(Box::new(move || std::fs::rename(from, to).is_ok()));
        } else {
            // autre disque
            if let Err(e) = std::fs::copy(to, from) {
                let _ = std::fs::remove_file(from);
                return self.breaks(msg!("Can't move back {1}: {2}", name, e));
            }
            let copy = from.to_path_buf();
            self.undo.push(Box::new(move || std::fs::remove_file(copy).is_ok()));
            self.host.adopt(from);
            set_modified(from, modified(to));
            if !self.set_aside(to) {
                return self.breaks(msg!("Can't move back {1}", name));
            }
        }
        self.good(msg!("Moved back: {1}", paths::file_name(from)));
        let mut ok = true;
        if state.missing.contains(&paths::canonical_or(from)) {
            ok = self.restore_file(from, None, false, false, state) // modifié avant d'être déplacé
        }
        if self.broken || self.latest_backup(to).is_none() {
            return ok;
        }
        state.done.remove(&paths::canonical_or(to)); // un fichier écrasé par le déplacement
        self.restore_file(to, None, false, false, state) && ok
    }

    fn uninstall(&mut self, p: &Path, data: &'a Bytes, rule: IfExists, state: &mut Restoring<'a>) -> bool {
        self.touched.insert(paths::canonical_or(&paths::parent(p)));
        let (mut ok, mut any) = (true, false);
        for n in 0..if rule == IfExists::Rename { MAX_NUMBER } else { 1 } {
            // sans note, le fichier était là avant nous
            let q = paths::numbered(p, n);
            let place = paths::canonical_or(&q);
            if !self.noted(&q, false) && !self.exports.contains(&place) {
                continue;
            }
            any = true;
            let before = payload::read_file(&q);
            let replaced = state.moved_away.contains(&place);
            let restored = self.restore_file(&q, Some(data), false, false, state);
            if self.broken {
                return false;
            }
            ok &= restored;
            if !restored {
                continue;
            }
            // Encore là, ou déplacé plus loin par le script : les modules suivants en ont besoin pour se restaurer.
            let unfinished = match payload::read_file(&q) {
                Some(now) => now == *data || Some(&now) == before.as_ref(),
                None => before.is_none() && !replaced,
            };
            if unfinished {
                state.added.push(Added { path: q, data, before, replaced })
            } else {
                self.noted(&q, true);
            }
        }
        if !any && p.exists() {
            self.info(msg!("Not added by this patch, kept: {1}", p.display()))
        }
        ok
    }

    fn finish(&mut self, replaced: bool, state: &mut Restoring<'a>) -> bool {
        let (now, later) = std::mem::take(&mut state.added).into_iter().partition(|a| a.replaced == replaced);
        state.added = later;
        let now: Vec<Added> = now;
        now.iter().filter(|a| !(self.broken || self.finish_added(a, state))).count() == 0
    }

    /// La sauvegarde d'un fichier ajouté puis modifié est le fichier ajouté lui-même : l'enlever, ou remonter à ce
    /// qu'il remplaçait.
    fn finish_added(&mut self, a: &Added<'a>, state: &mut Restoring<'a>) -> bool {
        while a.path.exists() {
            let now = payload::read_file(&a.path);
            if now.as_ref() != Some(a.data) {
                // Patch lancé deux fois : la dernière sauvegarde est le résultat du premier passage, la précédente le
                // fichier ajouté.
                let bak = self.latest_backup(&a.path).and_then(|b| payload::read_file(&b));
                let again = now.is_some() && now == a.before && bak.as_ref() == Some(a.data);
                if !again && a.before.is_none() {
                    return self.fail(msg!("Changed since the patch, not removed: {1}", paths::file_name(&a.path)));
                }
                if !again {
                    break; // l'original, ou la version de l'utilisateur
                }
            }
            state.done.remove(&paths::canonical_or(&a.path));
            if !self.restore_file(&a.path, Some(a.data), false, false, state) {
                return false;
            }
        }
        self.noted(&a.path, true);
        true
    }

    /// Enlève les dossiers créés par ce patch et redevenus vides. `ok` : tout est restauré, un dossier encore occupé est
    /// laissé à l'utilisateur.
    fn remove_folders(&mut self, ok: bool) {
        let ours: BTreeSet<PathBuf> = self.touched.iter().flat_map(|p| p.ancestors()).map(Path::to_path_buf).collect();
        let deepest = |mut v: Vec<PathBuf>| {
            v.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
            v
        };
        for holder in deepest(ours.iter().cloned().collect()) {
            let folders = self.ledger(&holder).folders.iter().map(|f| if f == "." { holder.clone() } else { holder.join(f) }).collect();
            for p in deepest(folders) {
                if !ours.contains(&p) {
                    continue; // créé par un autre patch
                }
                let whole = p == holder;
                let l = self.ledger(&holder);
                let mut busy = whole && (l.folders.len() > 1 || !l.files.is_empty());
                let real = paths::is_dir_itself(&p);
                if real {
                    let mut entries = std::fs::read_dir(&p).into_iter().flatten().flatten();
                    busy |= entries.any(|e| !whole || e.file_name() != LEDGER);
                    if !busy {
                        if whole {
                            let _ = std::fs::remove_file(p.join(LEDGER));
                        }
                        busy = std::fs::remove_dir(&p).is_err();
                        if !busy {
                            self.good(msg!("Folder removed: {1}", p.display()))
                        }
                    }
                }
                if !real || !busy || ok {
                    let l = self.ledger(&holder);
                    l.folders.remove(&paths::relative_to(&p, &holder));
                    l.dirty = true;
                }
            }
            if !holder.is_dir() {
                *self.ledger(&holder) = Ledger::default() // plus rien à noter
            }
            self.flush_ledgers();
        }
    }
}
