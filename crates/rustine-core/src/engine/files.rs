//! Modules qui lisent et écrivent des fichiers, sauvegardes et note des ajouts.

use super::*;
use crate::binary::{self, Image, Pattern, hex};
use crate::text::{TextFile, apply_text};

enum Put {
    Failed,
    Written,
    /// Le même fichier était déjà là.
    Current,
    Skipped,
}

fn denied() -> String {
    msg!("access denied or disk full")
}

/// Contenu attendu par [File Check] ; `Err` : pourquoi il ne convient pas.
pub(super) fn conforms(m: &FileCheck, d: &[u8]) -> Result<(), String> {
    if m.check_size && d.len() as u64 != m.size {
        return Err(msg!("different filesize."));
    }
    if m.check_crc && binary::crc32(d) != m.crc {
        return Err(msg!("different CRC32."));
    }
    if m.check_md5 && !binary::md5(d).eq_ignore_ascii_case(&m.md5) {
        return Err(msg!("different MD5."));
    }
    if m.check_pattern {
        let p = Pattern::parse(&m.pattern).ok_or_else(|| msg!("invalid pattern."))?;
        let found = if m.at_offset {
            usize::try_from(m.offset).ok().and_then(|o| d.get(o..)).is_some_and(|d| p.fits(d))
        } else {
            !binary::find_pattern(d, &p, 1).is_empty()
        };
        if !found {
            return Err(msg!("pattern not found."));
        }
    }
    Ok(())
}

pub(super) fn backup_name(p: &Path, n: usize) -> PathBuf {
    paths::appended(p, &if n == 1 { ".bak".into() } else { format!(".bak{n}") })
}

impl Engine<'_> {
    pub(super) fn backup(&mut self, p: &Path) -> bool {
        if self.backed_up.contains(p) {
            return true;
        }
        self.wrote = true;
        let Some(data) = self.read(p) else { return self.fail(msg!("Can't read {1}", paths::file_name(p))) };
        for bak in (1..1000).map(|i| backup_name(p, i)) {
            if self.exists(&bak) || paths::present(&bak) {
                if self.read(&bak).as_ref() != Some(&data) {
                    continue; // autre version : gardée
                }
                if self.opt.simulate {
                    self.backed_up.insert(p.into());
                    return true;
                }
            } else if self.opt.simulate {
                let mut v = self.overlay(p).unwrap_or(Virtual { source: Some(p.into()), ..Default::default() });
                (v.path, v.present, v.backup) = (bak, true, true);
                if !self.pretend(v) {
                    return false;
                }
                self.backed_up.insert(p.into());
                return true;
            } else if std::fs::copy(p, &bak).is_err() {
                let _ = std::fs::remove_file(&bak);
                return self.fail(msg!("Can't create the backup file {1} (write protected folder?)", paths::file_name(&bak)));
            } else {
                self.host.adopt(&bak)
            }
            // La sauvegarde garde la date du fichier, pour la rendre à la restauration.
            set_modified(&bak, modified(p));
            self.backed_up.insert(p.into());
            self.info(msg!("Backup: {1}", paths::file_name(&bak)));
            return true;
        }
        self.fail(msg!("Too many backup files."))
    }

    /// Écrit à côté puis remplace : un échec laisse le fichier intact.
    fn store(&mut self, path: &Path, original: &Bytes, data: Bytes, keep_time: bool, used: bool) -> bool {
        if self.opt.simulate {
            let p = paths::canonical_or(path);
            if data != *original
                && (!self.backup(&p) || !self.pretend(Virtual { path: p.clone(), present: true, data: data.into(), ..Default::default() }))
            {
                return false;
            }
            self.set_last(&p);
            return true;
        }
        let Ok(p) = paths::canonical(path) else { return self.fail(msg!("Can't access {1}", paths::file_name(path))) };
        if data != *original {
            if !self.backup(&p) {
                return false;
            }
            let time = modified(&p).filter(|_| keep_time);
            let tmp = paths::appended(&p, TEMPORARY);
            let _ = std::fs::remove_file(&tmp);
            let written = if payload::write_file(&tmp, &data) { self.host.replace_file(&tmp, &p, used) } else { Err(denied()) };
            if let Err(e) = written {
                let _ = std::fs::remove_file(&tmp);
                return self.fail(msg!("Can't write {1}: {2}", paths::file_name(&p), e));
            }
            set_modified(&p, time);
        }
        self.set_last(&p);
        true
    }

    /// La cible d'un module et son contenu.
    fn open(&mut self, target: &str) -> Option<(PathBuf, Shared)> {
        let p = self.locate(target, true)?;
        let Some(data) = self.read(&p) else {
            self.fail(msg!("Can't read {1}", paths::file_name(&p)));
            return None;
        };
        self.info(msg!("File: {1}", paths::file_name(&p)));
        Some((p, data))
    }

    fn fix_checksum(&self, d: &mut Bytes) {
        if !binary::fix_pe_checksum(d) {
            self.info(msg!("Not a PE file: checksum ignored."))
        }
    }

    pub(super) fn offset_patch(&mut self, m: &OffsetPatch) -> bool {
        let Some((p, original)) = self.open(&m.target) else { return false };
        let image = match m.mode {
            AddrMode::File => Image::default(),
            _ => match Image::parse(&original) {
                Some(im) => im,
                None => return self.fail(msg!("Not a PE or ELF file.")),
            },
        };
        let size = if m.new_size > 0 { m.new_size } else { original.len() as u64 };
        if size > 1 << 32 {
            return self.fail(msg!("New filesize is too big."));
        }
        let mut changes = Vec::with_capacity(m.entries.len());
        for e in &m.entries {
            match image.to_offset(e.offset, m.mode).filter(|&o| o < size) {
                Some(o) => changes.push((o as usize, e)),
                None => return self.fail(msg!("Invalid offset: {1}", hex(e.offset))),
            }
        }
        // Un même octet peut apparaître plusieurs fois : c'est l'état final qui compte.
        let mut data = original.to_vec();
        data.resize(size as usize, 0);
        let resized = data.clone();
        for (at, e) in &changes {
            data[*at] = e.new_byte
        }
        if data == resized && size == original.len() as u64 && !m.entries.is_empty() {
            self.good(msg!("Already patched."));
            self.already += 1;
            self.set_last(&p);
            return true;
        }
        if m.old_size > 0 && original.len() as u64 != m.old_size {
            return self.fail(msg!("Wrong filesize: this is not the expected version."));
        }
        if m.check_crc && binary::crc32(&original) != m.crc {
            return self.fail(msg!("Wrong CRC32: this is not the expected version."));
        }
        if !m.skip_old_bytes {
            let mut state = resized;
            for (at, e) in &changes {
                let found = std::mem::replace(&mut state[*at], e.new_byte);
                if found != e.old_byte {
                    let (found, old) = (format!("{found:02X}"), format!("{:02X}", e.old_byte));
                    return self.fail(msg!("Wrong byte at {1}: {2} instead of {3}", hex(e.offset), found, old));
                }
            }
        }
        if m.fix_checksum {
            self.fix_checksum(&mut data)
        }
        if !self.store(&p, &original, data, m.keep_time, m.try_used) {
            return false;
        }
        self.good(msg!("{1} byte(s) patched.", m.entries.len()));
        true
    }

    pub(super) fn search_replace(&mut self, m: &SnrPatch) -> bool {
        let Some((p, original)) = self.open(&m.target) else { return false };
        let mut data = original.to_vec();
        let mut ok = true;
        for (i, e) in m.entries.iter().enumerate() {
            let label = msg!("Pattern #{1}: ", i + 1);
            self.progress(i as f64 / m.entries.len() as f64, &paths::file_name(&p));
            let (Some(mut s), Some(mut r)) = (Pattern::parse(&e.search), Pattern::parse(&e.replace)) else {
                ok = self.fail(label + &msg!("invalid."));
                continue;
            };
            binary::normalize_patterns(&mut s, &mut r);
            let hits = binary::search_and_replace(&mut data, &s, &r, e.nth);
            if !hits.is_empty() {
                let (places, more) = places(hits.iter().map(|&h| h as u64));
                self.good(label + &msg!("patched{1}{2}", places, more));
            } else if !binary::find_pattern(&data, &s.replaced(&r), 1).is_empty() {
                // Le résultat du remplacement est déjà là.
                self.already += 1;
                self.good(label + &msg!("already patched."));
            } else {
                ok = self.fail(label + &msg!("not found."))
            }
        }
        if m.fix_checksum && data != *original {
            self.fix_checksum(&mut data)
        }
        self.store(&p, &original, data, m.keep_time, m.try_used) && ok
    }

    pub(super) fn text_patch(&mut self, m: &TextPatch) -> bool {
        let Some((p, original)) = self.open(&m.target) else { return false };
        let mut file = TextFile::decode(&original);
        let mut ok = true;
        for (i, e) in m.entries.iter().enumerate() {
            let mut e = e.clone();
            let label = msg!("Text #{1}: ", i + 1);
            self.progress(i as f64 / m.entries.len() as f64, &paths::file_name(&p));
            if e.find_env {
                e.find = self.expand(&e.find)
            }
            if e.mode != TextMode::Delete {
                if e.replace_env {
                    e.replace = self.expand(&e.replace)
                }
                if e.user_input {
                    let Some(typed) = self.host.input(&e.replace) else {
                        ok = self.fail(label + &msg!("no input."));
                        continue;
                    };
                    // La saisie n'est pas une expression : « $ » littéral.
                    e.replace = if e.regex { typed.replace('$', "$$") } else { typed }
                }
            }
            match apply_text(&mut file.text, &e) {
                Err(why) => ok = self.fail(label + &why),
                Ok(0) => ok = self.fail(label + &msg!("not found.")),
                Ok(n) => self.good(label + &msg!("{1} match(es) patched.", n)),
            }
        }
        let Some(data) = file.encode() else { return self.fail(msg!("The new text can't be stored in the encoding of this file.")) };
        self.store(&p, &original, data, m.keep_time, m.try_used) && ok
    }

    pub(super) fn file_check(&mut self, m: &FileCheck) -> bool {
        let Some(p) = self.locate(&m.target, has_wildcard(&m.target)) else { return false };
        let name = paths::file_name(&p) + ": ";
        if m.writable
            && !self.inspecting
            && self.overlay(&p).is_none()
            && std::fs::OpenOptions::new().read(true).write(true).open(&p).is_err()
        {
            return self.fail(name + &msg!("no write access."));
        }
        if m.check_size || m.check_crc || m.check_md5 || m.check_pattern {
            let Some(d) = self.read(&p) else { return self.fail(name + &msg!("can't be read.")) };
            if let Err(problem) = conforms(m, &d) {
                return self.fail(name + &problem);
            }
        }
        self.set_last(&p);
        self.good(name + &msg!("OK"));
        true
    }

    /// Écrit un fichier joint. `p` change avec IfExists::Rename. `holder` : dossier de la note ; `None` : ajout non
    /// suivi, que la restauration laisse à l'utilisateur.
    fn install(&mut self, p: &mut PathBuf, data: &Bytes, rule: IfExists, holder: Option<&Path>) -> Put {
        let refuse = |e: &Self, text: String| {
            e.fail(text);
            Put::Failed
        };
        if paths::file_name(p).is_empty() {
            return refuse(self, msg!("No file name: {1}", p.display()));
        }
        if rule == IfExists::Rename {
            let wanted = p.clone();
            let mut n = 0;
            while self.exists(p) {
                if self.noted(p, false) && self.read(p).is_some_and(|d| *d == *data) {
                    return Put::Current; // déjà ajouté par une exécution précédente
                }
                n += 1;
                if n >= MAX_NUMBER {
                    return refuse(self, msg!("Too many files named {1}", paths::file_name(&wanted)));
                }
                *p = paths::numbered(&wanted, n);
            }
        }
        let present = self.exists(p);
        let shown = p.display().to_string();
        if present {
            if !self.is_file(p) {
                return refuse(self, msg!("Not a file: {1}", shown));
            }
            if rule == IfExists::Skip {
                return Put::Skipped;
            }
            if holder.is_some() && self.read(p).is_some_and(|d| *d == *data) {
                self.already += 1;
                return Put::Current; // rien à écrire, ni à demander
            }
            if rule == IfExists::Ask && self.opt.simulate {
                self.info(msg!("The patch will ask before overwriting: {1}", shown))
            } else if rule == IfExists::Ask && !self.host.confirm_overwrite(&shown) {
                return refuse(self, msg!("Not overwritten: {1}", paths::file_name(p)));
            }
            if !self.backup(p) {
                return Put::Failed;
            }
            if !self.opt.simulate {
                add_write(p);
            }
        } else if holder.is_some() {
            self.make_folders(&paths::parent(p))
        } else if !self.opt.simulate {
            let _ = std::fs::create_dir_all(paths::parent(p));
        }
        if self.opt.simulate {
            if !self.pretend(Virtual { path: p.clone(), present: true, data: data.clone().into(), ..Default::default() }) {
                return Put::Failed;
            }
        } else {
            let tmp = paths::appended(p, TEMPORARY);
            let written = if !payload::write_file(&tmp, data) {
                Err(denied())
            } else if present {
                self.host.replace_file(&tmp, p, false)
            } else {
                std::fs::rename(&tmp, &*p).map_err(|_| denied())
            };
            if let Err(e) = written {
                let _ = std::fs::remove_file(&tmp);
                return refuse(self, msg!("Can't write {1}: {2}", shown, e));
            }
            self.wrote = true;
            if !present {
                self.host.adopt(p)
            }
        }
        if let Some(h) = holder {
            self.note(p, h) // le contenu ne suffit pas à savoir si le fichier vient de nous
        }
        Put::Written
    }

    pub(super) fn attached_file(&mut self, m: &AttachedFile) -> bool {
        let select = m.select_path && m.to == Destination::Path;
        let mut p = if select {
            let name = if m.path.is_empty() { "file".into() } else { paths::file_name(&self.resolve(&m.path)) };
            let Some(picked) = self.answer(&format!("export {}", self.at), |h| h.pick_save(&name)) else {
                return self.fail(msg!("No export path selected."));
            };
            let p = PathBuf::from(picked);
            self.exports.insert(paths::canonical_or(&p));
            p
        } else {
            match self.destination(&m.path, m.to, &m.base, m.known) {
                Some(p) => p,
                None => return false,
            }
        };
        let folder = paths::parent(&p);
        // Le sélecteur a déjà demandé confirmation.
        let (rule, holder) = if select { (IfExists::Overwrite, None) } else { (m.rule(), Some(folder.as_path())) };
        let put = self.install(&mut p, &m.data, rule, holder);
        let shown = p.display().to_string();
        let written = match put {
            Put::Failed => return false,
            Put::Skipped => {
                self.info(msg!("Already there, kept: {1}", shown));
                return true;
            }
            Put::Written => {
                self.good(msg!("Exported: {1}", shown));
                true
            }
            Put::Current => {
                self.good(msg!("Already up to date: {1}", shown));
                false
            }
        };
        let ours = written || self.noted(&p, false); // sinon, le fichier de l'utilisateur : ni attributs, ni suppression
        let parameters = self.expand(&m.parameters);
        if self.opt.simulate {
            if m.execute {
                let parameters = if m.parameters.is_empty() { String::new() } else { format!(" {parameters}") };
                self.actions.push(msg!("Run: {1}{2}", shown, parameters));
                if m.delete_after && ours {
                    return self.pretend_missing(&p);
                }
            }
            return true;
        }
        if ours {
            let mut a = m.attributes.clone();
            a.executable |= m.execute && !cfg!(windows);
            if let Err(e) = self.host.set_attributes(&p, &a) {
                self.fail(msg!("Couldn't apply file attributes: {1}", e));
            }
        }
        if !m.execute {
            return true;
        }
        let name = paths::file_name(&p);
        let ok = match self.host.execute(&p, &parameters, m.wait || m.delete_after) {
            Ok(()) => {
                self.good(msg!("Executed: {1}", name));
                true
            }
            Err(e) => self.fail(msg!("Can't execute {1}: {2}", name, e)),
        };
        if m.delete_after && ours {
            add_write(&p);
            if std::fs::remove_file(&p).is_err() {
                self.fail(msg!("Can't delete {1}", name));
            } else if self.latest_backup(&p).is_none() {
                self.noted(&p, true);
            }
        }
        ok
    }

    pub(super) fn attached_folder(&mut self, m: &AttachedFolder) -> bool {
        let Some(root) = self.destination(&m.path, m.to, &m.base, m.known) else { return false };
        if let Some(f) = m.files.iter().find(|f| !paths::inside(&f.path)) {
            return self.fail(msg!("Invalid path in the folder: {1}", f.path));
        }
        let mut rule = m.if_exists;
        if rule == IfExists::Ask {
            // une seule question, avant d'écrire quoi que ce soit
            let mut conflicts = 0;
            for f in &m.files {
                let p = root.join(&f.path);
                if self.is_file(&p) && self.read(&p).is_none_or(|d| *d != f.data) {
                    conflicts += 1
                }
            }
            if conflicts > 0 && self.opt.simulate {
                self.info(msg!("The patch will ask before overwriting {1} file(s).", conflicts))
            } else if conflicts > 0 && !self.host.confirm_overwrite(&format!("{} ({conflicts} file(s))", root.display())) {
                return self.fail(msg!("Nothing exported: {1} file(s) not overwritten.", conflicts));
            }
            rule = IfExists::Overwrite
        }
        self.make_folders(&root);
        let (mut written, mut kept, mut failed) = (0, 0, 0);
        for (i, f) in m.files.iter().enumerate() {
            if self.cancelled() {
                return self.fail(msg!("Cancelled."));
            }
            self.progress(i as f64 / m.files.len() as f64, &f.path);
            let mut p = root.join(&f.path);
            match self.install(&mut p, &f.data, rule, Some(&root)) {
                Put::Failed => failed += 1,
                Put::Current | Put::Skipped => kept += 1,
                Put::Written => {
                    written += 1;
                    let a = FileAttributes { executable: f.executable, ..Default::default() };
                    if f.executable
                        && !self.opt.simulate
                        && let Err(e) = self.host.set_attributes(&p, &a)
                    {
                        self.fail(msg!("Couldn't apply file attributes: {1}", e));
                    }
                }
            }
        }
        for e in m.empty_folders.iter().filter(|e| paths::inside(e)) {
            self.make_folders(&root.join(e))
        }
        self.host.log(if failed > 0 { Level::Info } else { Level::Good }, &msg!("Exported: {1} file(s) to {2}", written, root.display()));
        if kept > 0 {
            self.info(msg!("{1} file(s) already there, kept.", kept))
        }
        failed == 0 || self.fail(msg!("{1} file(s) not exported.", failed))
    }

    pub(super) fn delete_file(&mut self, m: &DeleteFile) -> bool {
        let p = self.resolve(&m.target);
        if !self.is_file(&p) {
            return self.fail(msg!("File not found: {1}", p.display()));
        }
        if !self.backup(&p) {
            return false;
        }
        if self.opt.simulate {
            if !self.pretend_missing(&p) {
                return false;
            }
        } else {
            add_write(&p);
            if let Err(e) = std::fs::remove_file(&p) {
                return self.fail(msg!("Can't delete {1}: {2}", p.display(), e));
            }
        }
        self.good(msg!("Deleted: {1}", p.display()));
        true
    }

    pub(super) fn move_destination(&self, m: &MoveFile, source: &Path) -> PathBuf {
        let to = self.resolve(&m.destination);
        if paths::file_name(&to).is_empty() || self.is_folder(&to) { to.join(source.file_name().unwrap_or_default()) } else { to }
    }

    pub(super) fn move_file(&mut self, m: &MoveFile) -> bool {
        if let Some(v) = self.unknown_variable(&m.destination) {
            return self.fail(msg!("Unknown variable: %{1}%", v));
        }
        let from = self.resolve(&m.source);
        let to = self.move_destination(m, &from);
        if self.originals {
            self.assume_moved(&from, &to)
        }
        if !self.is_file(&from) {
            return self.fail(msg!("File not found: {1}", from.display()));
        }
        if paths::canonical_or(&from) == paths::canonical_or(&to) {
            return self.fail(msg!("Source and destination are the same file."));
        }
        if self.exists(&to) {
            if !self.is_file(&to) {
                return self.fail(msg!("Not a file: {1}", to.display()));
            }
            if !m.overwrite && self.opt.simulate {
                self.info(msg!("The patch will ask before overwriting: {1}", to.display()))
            } else if !m.overwrite && !self.host.confirm_overwrite(&paths::text(&to)) {
                return self.fail(msg!("Not overwritten: {1}", paths::file_name(&to)));
            }
            if !self.backup(&to) {
                return false;
            }
            if !self.opt.simulate {
                add_write(&to);
            }
        } else {
            self.make_folders(&paths::parent(&to))
        }
        let name = paths::file_name(&from);
        if self.opt.simulate {
            let mut moved = self.overlay(&from).unwrap_or(Virtual { present: true, source: Some(from.clone()), ..Default::default() });
            (moved.path, moved.backup) = (to.clone(), false);
            if !self.pretend(moved) || !self.pretend_missing(&from) {
                return false;
            }
        } else if std::fs::rename(&from, &to).is_err() {
            // autre disque
            if let Err(e) = std::fs::copy(&from, &to) {
                return self.fail(msg!("Can't move {1}: {2}", name, e));
            }
            self.host.adopt(&to);
            set_modified(&to, modified(&from));
            if let Err(e) = std::fs::remove_file(&from) {
                self.wrote = true;
                return self.fail(msg!("Copied, but can't delete {1}: {2}", name, e));
            }
        }
        self.wrote = true;
        // C'est maintenant un autre fichier : à sauvegarder s'il est modifié.
        self.backed_up.remove(&to);
        self.backed_up.remove(&paths::canonical_or(&to));
        self.set_last(&to);
        self.good(msg!("Moved: {1} -> {2}", name, to.display()));
        true
    }

    pub(super) fn file_time(&mut self, m: &FileTime) -> bool {
        let Some(p) = self.locate(&m.target, false) else { return false };
        let name = paths::file_name(&p);
        let variable = lower(&m.variable);
        if !m.write {
            let unknown = self.opt.simulate && self.overlay(&p).is_some();
            let times = if unknown { Ok(FileTimes::default()) } else { self.host.read_times(&p) };
            return match times {
                Ok(t) => {
                    self.times.insert(variable, t);
                    self.good(msg!("File time read: {1}", name));
                    true
                }
                Err(e) => self.fail(format!("{name}: {e}")),
            };
        }
        let Some(t) = self.times.get(&variable) else { return self.fail(msg!("No file time was read as '{1}'.", m.variable)) };
        if self.opt.simulate {
            self.actions.push(msg!("Dates changed: {1}", p.display()))
        } else if let Err(e) = self.host.write_times(&p, t, [m.created, m.accessed, m.modified]) {
            return self.fail(format!("{name}: {e}"));
        }
        self.good(msg!("File time written: {1}", name));
        true
    }

    // ---------------------------------------------------------------- note des ajouts

    pub(super) fn ledger(&mut self, dir: &Path) -> &mut Ledger {
        self.ledgers.entry(dir.into()).or_insert_with(|| {
            let mut l = Ledger::default();
            let text = std::fs::read(dir.join(LEDGER)).unwrap_or_default();
            for line in String::from_utf8_lossy(&text).split('\n') {
                match line.split_once(' ') {
                    Some(("D", p)) if paths::inside(p) => l.folders.insert(p.into()),
                    Some(("F", p)) if paths::inside(p) => l.files.insert(p.into()),
                    _ => false,
                };
            }
            l
        })
    }

    /// La note la plus proche.
    fn ledger_above(&mut self, dir: &Path) -> Option<PathBuf> {
        let mut dir = dir.to_path_buf();
        loop {
            if !self.ledger(&dir).is_empty() {
                return Some(dir);
            }
            if !paths::has_relative_part(&dir) || !dir.pop() {
                return None;
            }
        }
    }

    pub(super) fn flush_ledgers(&mut self) {
        if self.opt.simulate {
            return;
        }
        for (dir, l) in &mut self.ledgers {
            if !std::mem::take(&mut l.dirty) {
                continue;
            }
            let p = dir.join(LEDGER);
            let _ = std::fs::remove_file(&p); // caché sous Windows : ne s'ouvre pas pour être remplacé
            if l.is_empty() {
                continue;
            }
            let lines = l.folders.iter().map(|f| format!("D {f}\n")).chain(l.files.iter().map(|f| format!("F {f}\n")));
            if !payload::write_file(&p, lines.collect::<String>().as_bytes()) {
                self.host.log(Level::Bad, &msg!("Can't write in {1}: Restore will not know what was added there.", dir.display()));
                continue;
            }
            self.host.adopt(&p);
            if cfg!(windows) {
                let _ = self.host.set_attributes(&p, &FileAttributes { hidden: true, ..Default::default() });
            }
        }
    }

    /// Crée un dossier et ses parents, et note ceux qui n'existaient pas.
    pub(super) fn make_folders(&mut self, wanted: &Path) {
        let dir = paths::canonical_or(wanted);
        let mut missing = vec![]; // du plus profond au plus proche de la racine
        for p in dir.ancestors() {
            if !paths::has_relative_part(p) || self.exists(p) {
                break;
            }
            missing.push(p.to_path_buf());
        }
        let Some(top) = missing.last().cloned() else { return };
        if self.opt.simulate {
            for p in &missing {
                self.virtual_folders.insert(key_of(p), p.clone());
            }
        } else {
            let _ = std::fs::create_dir_all(&dir); // un échec se verra à l'écriture du fichier
            missing.iter().rev().for_each(|p| self.host.adopt(p)); // le parent d'abord
        }
        if !self.is_folder(&top) {
            return;
        }
        let holder = self.ledger_above(&top).unwrap_or(top);
        for p in missing {
            if self.is_folder(&p) {
                let l = self.ledger(&holder);
                l.dirty |= l.folders.insert(paths::relative_to(&p, &holder));
            }
        }
    }

    fn note(&mut self, file: &Path, dir: &Path) {
        let p = paths::place_of(file);
        let holder = self.ledger_above(&paths::parent(&p)).unwrap_or_else(|| paths::canonical_or(dir));
        let l = self.ledger(&holder);
        l.dirty |= l.files.insert(paths::relative_to(&p, &holder));
    }

    pub(super) fn noted(&mut self, file: &Path, forget: bool) -> bool {
        let p = paths::place_of(file);
        for dir in p.ancestors().skip(1) {
            let entry = paths::relative_to(&p, dir);
            let l = self.ledger(dir);
            if l.files.contains(&entry) {
                if forget {
                    l.files.remove(&entry);
                    l.dirty = true;
                }
                return true;
            }
        }
        false
    }
}

/// « @ 00001234, 00005678 » et, s'il y en a plus de quatre, leur nombre.
pub(super) fn places(hits: impl ExactSizeIterator<Item = u64>) -> (String, String) {
    let n = hits.len();
    let list: Vec<String> = hits.take(4).map(hex).collect();
    (format!(" @ {}", list.join(", ")), if n > 4 { format!(", ... ({n})") } else { String::new() })
}
