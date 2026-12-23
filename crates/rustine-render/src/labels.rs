//! Textes de la fenêtre du patch.

use rustine_core::messages::Language;

pub struct Labels {
    pub author: &'static str,
    pub date: &'static str,
    pub info: &'static str,
    pub log: &'static str,
    pub apply: &'static str,
    pub restore: &'static str,
    /// Quand le bouton est trop étroit.
    pub restore_short: &'static str,
    pub about: &'static str,
    pub exit: &'static str,
    pub input: &'static str,
    pub overwrite: &'static str,
    pub yes: &'static str,
    pub no: &'static str,
    pub cancel: &'static str,
    pub restore_question: &'static str,
    pub overwrite_question: &'static str,
    pub done: &'static str,
    pub failed: &'static str,
    pub simulate: &'static str,
    pub copy: &'static str,
    pub copied: &'static str,
    pub save: &'static str,
    /// Aperçu : titre, patch, restauration.
    pub sample: [&'static str; 3],
    pub language: Language,
}

const ENGLISH: Labels = Labels {
    author: "Author",
    date: "Release Date",
    info: "Release Info",
    log: "Log",
    apply: "Patch",
    restore: "Restore",
    restore_short: "Restore",
    about: "About",
    exit: "Exit",
    input: "Input",
    overwrite: "Overwrite",
    yes: "Yes",
    no: "No",
    cancel: "Cancel",
    restore_question: "Put the original files back?\n\nThe patched files are replaced by their backups (*.bak), and the added files are removed.",
    overwrite_question: "File already exists. Overwrite it?",
    done: "Done",
    failed: "Failed",
    simulate: "Simulate",
    copy: "Copy",
    copied: "Copied",
    save: "Save",
    sample: ["[Preview]", "Demo: updated example.txt", "Demo: restored example.txt"],
    language: Language::English,
};
const FRENCH: Labels = Labels {
    author: "Auteur",
    date: "Date",
    info: "Informations",
    log: "Journal",
    apply: "Appliquer",
    restore: "Restaurer",
    restore_short: "Rétabl.",
    about: "À propos",
    exit: "Quitter",
    input: "Saisie",
    overwrite: "Remplacer",
    yes: "Oui",
    no: "Non",
    cancel: "Annuler",
    restore_question: "Restaurer les fichiers d’origine ?\n\nLes sauvegardes (*.bak) remplaceront les fichiers modifiés et les fichiers ajoutés seront supprimés.",
    overwrite_question: "Ce fichier existe déjà. Le remplacer ?",
    done: "Terminé",
    failed: "Échec",
    simulate: "Simuler",
    copy: "Copier",
    copied: "Copié",
    save: "Enregistrer",
    sample: ["[Aperçu]", "Démo : exemple.txt mis à jour", "Démo : exemple.txt restauré"],
    language: Language::French,
};
const GERMAN: Labels = Labels {
    author: "Autor",
    date: "Datum",
    info: "Hinweise",
    log: "Protokoll",
    apply: "Anwenden",
    restore: "Zurücksetzen",
    restore_short: "Zurück",
    about: "Info",
    exit: "Beenden",
    input: "Eingabe",
    overwrite: "Ersetzen",
    yes: "Ja",
    no: "Nein",
    cancel: "Abbrechen",
    restore_question: "Originaldateien wiederherstellen?\n\nDie Sicherungen (*.bak) ersetzen die geänderten Dateien. Hinzugefügte Dateien werden entfernt.",
    overwrite_question: "Diese Datei existiert bereits. Ersetzen?",
    done: "Fertig",
    failed: "Fehlgeschlagen",
    simulate: "Simulieren",
    copy: "Kopieren",
    copied: "Kopiert",
    save: "Speichern",
    sample: ["[Vorschau]", "Demo: Beispiel.txt aktualisiert", "Demo: Beispiel.txt wiederhergestellt"],
    language: Language::German,
};
const SPANISH: Labels = Labels {
    author: "Autor",
    date: "Fecha",
    info: "Información",
    log: "Registro",
    apply: "Aplicar",
    restore: "Restaurar",
    restore_short: "Reponer",
    about: "Acerca de",
    exit: "Salir",
    input: "Entrada",
    overwrite: "Reemplazar",
    yes: "Sí",
    no: "No",
    cancel: "Cancelar",
    restore_question: "¿Restaurar los archivos originales?\n\nLas copias de seguridad (*.bak) reemplazarán los archivos modificados y se eliminarán los archivos añadidos.",
    overwrite_question: "El archivo ya existe. ¿Reemplazarlo?",
    done: "Terminado",
    failed: "Error",
    simulate: "Simular",
    copy: "Copiar",
    copied: "Copiado",
    save: "Guardar",
    sample: ["[Vista previa]", "Demo: ejemplo.txt actualizado", "Demo: ejemplo.txt restaurado"],
    language: Language::Spanish,
};

pub fn labels(language: Language) -> &'static Labels {
    match language {
        Language::English => &ENGLISH,
        Language::French => &FRENCH,
        Language::German => &GERMAN,
        Language::Spanish => &SPANISH,
    }
}

#[cfg(windows)]
pub fn system_language() -> Language {
    // SAFETY : sans argument ni condition.
    match unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF {
        0x0C => Language::French,
        0x07 => Language::German,
        0x0A => Language::Spanish,
        _ => Language::English,
    }
}
#[cfg(not(windows))]
pub fn system_language() -> Language {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    match set.as_deref().and_then(|l| l.split(['_', '.', '-', '@']).next()) {
        Some("fr") => Language::French,
        Some("de") => Language::German,
        Some("es") => Language::Spanish,
        _ => Language::English,
    }
}
