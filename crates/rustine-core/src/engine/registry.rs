//! Modules du registre.

use super::*;
use crate::binary::parse_hex;
use crate::regfile::{RegKind, parse_reg};

impl Engine<'_> {
    fn need_registry(&self) -> bool {
        if self.registry_changed {
            self.info(msg!("The registry changes above are not simulated: this result may differ."))
        }
        self.host.registry() || self.fail(msg!("There is no registry on this system."))
    }

    pub(super) fn registry_paths(&mut self, m: &RegistryPaths) -> bool {
        if !self.need_registry() {
            return false;
        }
        let mut ok = true;
        for e in &m.entries {
            let Some(v) = self.host.reg_read(&self.expand(&e.key), &self.expand(&e.value), m.reg64) else {
                ok = self.fail(msg!("{1}: registry value not found.", e.variable));
                continue;
            };
            let text = v.text().replace('"', "");
            let mut s = text.trim_end_matches(['\\', '/']);
            if e.trim {
                s = s.rfind(['\\', '/']).map_or(s, |cut| &s[..cut])
            }
            self.good(format!("{} = {s}", e.variable));
            self.vars.insert(lower(&e.variable), s.into());
        }
        ok
    }

    pub(super) fn registry_check(&mut self, m: &RegistryCheck) -> bool {
        if !self.need_registry() {
            return false;
        }
        let key = self.expand(&m.key);
        let result = |good: bool| {
            if good {
                self.good(msg!("Registry check OK"));
                true
            } else {
                self.fail(msg!("Registry check failed: {1}", key))
            }
        };
        if matches!(m.query, RegQuery::KeyExists | RegQuery::KeyMissing) {
            return result(self.host.reg_key_exists(&key, m.reg64) == (m.query == RegQuery::KeyExists));
        }
        let v = self.host.reg_read(&key, &self.expand(&m.value), m.reg64).filter(|v| m.kind == ANY_TYPE || v.kind == m.kind);
        let v = match (m.query, v) {
            (RegQuery::ValueMissing, v) => return result(v.is_none()),
            (RegQuery::ValueExists, v) => return result(v.is_some()),
            (_, None) => return result(false),
            (_, Some(v)) => v,
        };
        let (found, expected) = (v.text(), self.expand(&m.expected));
        if m.query == RegQuery::Regex {
            return match text::matches_regex(&found, &m.expected, m.case_sensitive) {
                Ok(hit) => result(hit),
                Err(e) => self.fail(e),
            };
        }
        let same = if matches!(v.kind, 4 | 11) && expected.starts_with("0x") {
            parse_hex(&expected).is_some_and(|n| n.to_string() == found)
        } else {
            text::matches_whole(&found, &expected, m.case_sensitive, m.single_wildcard, m.multi_wildcard)
        };
        result(same == (m.query == RegQuery::Equals))
    }

    /// « $question$ » : saisie de l'utilisateur.
    fn registry_text(&self, s: &str, resolve_env: bool) -> Option<String> {
        let s = if resolve_env { self.expand(s) } else { s.into() };
        let mut o = String::new();
        let mut rest = s.as_str();
        while let Some((before, after)) = rest.split_once('$') {
            let Some((question, next)) = after.split_once('$') else { break };
            o += before;
            if question.is_empty() {
                o += "$$" // laissé tel quel
            } else {
                o += &self.host.input(question)?
            }
            rest = next;
        }
        Some(o + rest)
    }

    pub(super) fn registry_patch(&mut self, m: &RegistryPatch) -> bool {
        if !self.need_registry() {
            return false;
        }
        let ops = match parse_reg(&m.text, &mut |s| self.registry_text(s, m.resolve_env)) {
            Ok(ops) => ops,
            Err(e) => return self.fail(msg!("Registry patch: {1}", e)),
        };
        if self.inspecting {
            let done = ops.iter().all(|op| match op.kind {
                RegKind::CreateKey => self.host.reg_key_exists(&op.key, m.reg64),
                RegKind::DeleteKey => !self.host.reg_key_exists(&op.key, m.reg64),
                RegKind::SetValue => self.host.reg_read(&op.key, &op.name, m.reg64).as_ref() == Some(&op.value),
                RegKind::DeleteValue => self.host.reg_read(&op.key, &op.name, m.reg64).is_none(),
            });
            *if done { &mut self.already } else { &mut self.registry_pending } += 1;
            return true;
        }
        if self.opt.simulate {
            for op in &ops {
                let name = if op.name.is_empty() { msg!("(default)") } else { op.name.clone() };
                self.actions.push(match op.kind {
                    RegKind::CreateKey => msg!("Registry key: {1}", op.key),
                    RegKind::DeleteKey => msg!("Registry key deleted: {1}", op.key),
                    RegKind::SetValue => msg!("Registry value: {1}\\{2} = {3}", op.key, name, op.value.text()),
                    RegKind::DeleteValue => msg!("Registry value deleted: {1}\\{2}", op.key, name),
                });
            }
            self.registry_changed = true;
            return true;
        }
        for op in &ops {
            if let Err(e) = self.host.reg_apply(op, m.reg64) {
                return self.fail(format!("{}: {e}", op.key));
            }
        }
        self.good(msg!("Registry patched."));
        true
    }
}
