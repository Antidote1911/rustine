//! Messages du moteur et des patchs, dans la langue de l'utilisateur. Le texte anglais sert de clé.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    French,
    German,
    Spanish,
}
impl Language {
    pub const ALL: [Self; 4] = [Self::English, Self::French, Self::German, Self::Spanish];
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// À choisir au démarrage, avant de lancer un patch.
pub fn set_language(language: Language) {
    CURRENT.store(language as usize, Ordering::Relaxed)
}

/// L'anglais si le texte est inconnu.
pub fn translated(language: Language, english: &str) -> &str {
    static INDEX: LazyLock<HashMap<&str, &[&str; 4]>> = LazyLock::new(|| MESSAGES.iter().map(|m| (m[0], m)).collect());
    match (language, INDEX.get(english)) {
        (Language::English, _) | (_, None) => english,
        (_, Some(m)) => m[language as usize],
    }
}

/// `{1}`, `{2}`... sont remplacés par les arguments, jamais relus : un nom de fichier peut contenir `{2}`.
pub fn format_message(english: &str, args: &[&str]) -> String {
    let mut text = translated(Language::ALL[CURRENT.load(Ordering::Relaxed)], english);
    let mut out = String::with_capacity(text.len());
    while let Some(at) = text.find('{') {
        out.push_str(&text[..at]);
        text = &text[at..];
        let arg = match text.as_bytes() {
            [_, n @ b'1'..=b'9', b'}', ..] => args.get(usize::from(n - b'1')),
            _ => None,
        };
        if let Some(a) = arg {
            out.push_str(a);
            text = &text[3..];
        } else {
            out.push('{');
            text = &text[1..];
        }
    }
    out + text
}

#[macro_export]
macro_rules! msg {
    ($english:expr $(, $arg:expr)* $(,)?) => {
        $crate::messages::format_message($english, &[$(&$arg.to_string()),*])
    };
}

/// Anglais, français, allemand, espagnol.
/// La fenêtre du patch n'a que les caractères latins courants : pas d'apostrophe courbe ni de « œ ».
#[rustfmt::skip]
pub const MESSAGES: &[[&str; 4]] = &[
    // Titres des modules
    ["[Get Registry Paths]", "[Chemins du registre]", "[Registrierungspfade]", "[Rutas del registro]"],
    ["[Registry Check]", "[Test du registre]", "[Registrierungsprüfung]", "[Comprobar el registro]"],
    ["[Registry Patch]", "[Patch du registre]", "[Registrierungs-Patch]", "[Parche del registro]"],
    ["[Offset Patch]", "[Patch par offset]", "[Offset-Patch]", "[Parche por offset]"],
    ["[Search & Replace Patch]", "[Chercher et remplacer]", "[Suchen und Ersetzen]", "[Buscar y reemplazar]"],
    ["[Text Patch]", "[Patch de texte]", "[Text-Patch]", "[Parche de texto]"],
    ["[File Check]", "[Test de fichier]", "[Dateiprüfung]", "[Comprobar un archivo]"],
    ["[Attached File]", "[Fichier joint]", "[Angehängte Datei]", "[Archivo adjunto]"],
    ["[Event]", "[Événement]", "[Ereignis]", "[Evento]"],
    ["[Delete File]", "[Supprimer un fichier]", "[Datei löschen]", "[Eliminar un archivo]"],
    ["[Move File]", "[Déplacer un fichier]", "[Datei verschieben]", "[Mover un archivo]"],
    ["[File Time]", "[Dates d'un fichier]", "[Dateidatum]", "[Fechas de un archivo]"],
    ["[Find Next File]", "[Fichier suivant]", "[Nächste Datei]", "[Archivo siguiente]"],
    ["[Log Message]", "[Message]", "[Meldung]", "[Mensaje]"],
    ["[Check Windows Version]", "[Version de Windows]", "[Windows-Version]", "[Versión de Windows]"],
    ["[Loader]", "[Loader]", "[Loader]", "[Loader]"],
    ["[Set Folder]", "[Choisir un dossier]", "[Ordner festlegen]", "[Elegir una carpeta]"],
    ["[Attached Folder]", "[Dossier joint]", "[Angehängter Ordner]", "[Carpeta adjunta]"],

    // Résultat et questions
    ["PATCHING DONE", "PATCH APPLIQUÉ", "PATCH ANGEWENDET", "PARCHE APLICADO"],
    ["ALREADY APPLIED, NOTHING TO DO", "DÉJÀ APPLIQUÉ, RIEN À FAIRE", "BEREITS ANGEWENDET, NICHTS ZU TUN", "YA APLICADO, NADA QUE HACER"],
    ["Chosen when patching: {1}", "Choisi lors du patch : {1}", "Beim Patchen gewählt: {1}", "Elegido al aplicar el parche: {1}"],
    ["Patch already applied.", "Patch déjà appliqué.", "Patch bereits angewendet.", "Parche ya aplicado."],
    ["Patch partially applied.", "Patch partiellement appliqué.", "Patch teilweise angewendet.", "Parche aplicado parcialmente."],
    ["Patch applied, but some files have changed since.", "Patch appliqué, mais des fichiers ont changé depuis.", "Patch angewendet, aber einige Dateien wurden seitdem geändert.", "Parche aplicado, pero algunos archivos han cambiado desde entonces."],
    ["PATCHING FAILED", "ÉCHEC DU PATCH", "PATCH FEHLGESCHLAGEN", "EL PARCHE HA FALLADO"],
    ["SIMULATION: THE PATCH WOULD SUCCEED", "SIMULATION : LE PATCH RÉUSSIRAIT", "SIMULATION: DER PATCH WÜRDE GELINGEN", "SIMULACIÓN: EL PARCHE FUNCIONARÍA"],
    ["SIMULATION: THE PATCH WOULD FAIL", "SIMULATION : LE PATCH ÉCHOUERAIT", "SIMULATION: DER PATCH WÜRDE FEHLSCHLAGEN", "SIMULACIÓN: EL PARCHE FALLARÍA"],
    ["ORIGINAL FILES RESTORED", "FICHIERS D'ORIGINE RESTAURÉS", "ORIGINALDATEIEN WIEDERHERGESTELLT", "ARCHIVOS ORIGINALES RESTAURADOS"],
    ["RESTORE INCOMPLETE", "RESTAURATION INCOMPLÈTE", "WIEDERHERSTELLUNG UNVOLLSTÄNDIG", "RESTAURACIÓN INCOMPLETA"],
    ["RESTORE FAILED, NOTHING CHANGED", "ÉCHEC DE LA RESTAURATION, RIEN N'A CHANGÉ", "WIEDERHERSTELLUNG FEHLGESCHLAGEN, NICHTS GEÄNDERT", "LA RESTAURACIÓN HA FALLADO, NADA HA CAMBIADO"],
    ["Apply this patch? [y/N] ", "Appliquer ce patch ? [o/N] ", "Diesen Patch anwenden? [j/N] ", "¿Aplicar este parche? [s/N] "],
    ["Restore the original files? [y/N] ", "Restaurer les fichiers d'origine ? [o/N] ", "Originaldateien wiederherstellen? [j/N] ", "¿Restaurar los archivos originales? [s/N] "],
    ["Overwrite {1} ? [y/N] ", "Écraser {1} ? [o/N] ", "{1} überschreiben? [j/N] ", "¿Sobrescribir {1}? [s/N] "],
    ["Path of {1}: ", "Chemin de {1} : ", "Pfad von {1}: ", "Ruta de {1}: "],
    ["Export {1} to: ", "Exporter {1} vers : ", "{1} exportieren nach: ", "Exportar {1} a: "],
    ["Export {1}", "Exporter {1}", "{1} exportieren", "Exportar {1}"],
    ["Select {1}", "Sélectionner {1}", "{1} auswählen", "Seleccionar {1}"],
    ["Select the destination folder", "Sélectionnez le dossier de destination", "Zielordner auswählen", "Seleccione la carpeta de destino"],
    ["Select the folder: {1}", "Sélectionnez le dossier : {1}", "Ordner auswählen: {1}", "Seleccione la carpeta: {1}"],
    ["Select the folder that contains {1}", "Sélectionnez le dossier qui contient {1}", "Ordner auswählen, der {1} enthält", "Seleccione la carpeta que contiene {1}"],
    ["Select the folder where the files were installed", "Sélectionnez le dossier où les fichiers ont été installés", "Ordner auswählen, in dem die Dateien installiert wurden", "Seleccione la carpeta donde se instalaron los archivos"],
    ["Install kdialog or zenity to select a file or a folder, or copy this patch next to it.", "Installez kdialog ou zenity pour choisir un fichier ou un dossier, ou copiez ce patch à côté.", "Installieren Sie kdialog oder zenity, um eine Datei oder einen Ordner auszuwählen, oder kopieren Sie diesen Patch daneben.", "Instale kdialog o zenity para elegir un archivo o una carpeta, o copie este parche al lado."],
    ["Can't open the patch window.", "Impossible d'ouvrir la fenêtre du patch.", "Das Patch-Fenster kann nicht geöffnet werden.", "No se puede abrir la ventana del parche."],
    ["Patch integrity check failed. The file is damaged or has been modified.", "Le contrôle d'intégrité du patch a échoué. Le fichier est endommagé ou a été modifié.", "Die Integritätsprüfung des Patches ist fehlgeschlagen. Die Datei ist beschädigt oder wurde verändert.", "La comprobación de integridad del parche ha fallado. El archivo está dañado o ha sido modificado."],
    ["This is the Rustine patch template: it contains no patch data.", "Ceci est le modèle de patch de Rustine : il ne contient aucun patch.", "Dies ist die Patch-Vorlage von Rustine: Sie enthält keine Patch-Daten.", "Esta es la plantilla de parches de Rustine: no contiene ningún parche."],
    ["This patch needs administrator rights.", "Ce patch a besoin des droits d'administrateur.", "Dieser Patch benötigt Administratorrechte.", "Este parche necesita derechos de administrador."],
    ["Log saved: {1}", "Journal enregistré : {1}", "Protokoll gespeichert: {1}", "Registro guardado: {1}"],
    ["Failed.", "Échec.", "Fehlgeschlagen.", "Error."],
    ["Cancelled.", "Annulé.", "Abgebrochen.", "Cancelado."],
    ["cancelled", "annulé", "abgebrochen", "cancelado"],
    ["Error: {1}", "Erreur : {1}", "Fehler: {1}", "Error: {1}"],
    ["OK", "OK", "OK", "OK"],

    // Simulation
    ["[Changes]", "[Changements]", "[Änderungen]", "[Cambios]"],
    ["Added: {1} ({2})", "Ajouté : {1} ({2})", "Hinzugefügt: {1} ({2})", "Añadido: {1} ({2})"],
    ["Modified: {1} ({2}{3})", "Modifié : {1} ({2}{3})", "Geändert: {1} ({2}{3})", "Modificado: {1} ({2}{3})"],
    ["{1} bytes", "{1} octets", "{1} Bytes", "{1} bytes"],
    ["New folder: {1}", "Nouveau dossier : {1}", "Neuer Ordner: {1}", "Carpeta nueva: {1}"],
    ["Nothing would change.", "Rien ne changerait.", "Nichts würde sich ändern.", "Nada cambiaría."],
    ["{1} added, {2} modified, {3} deleted, {4} new backup(s) *.bak", "{1} ajouté(s), {2} modifié(s), {3} supprimé(s), {4} nouvelle(s) sauvegarde(s) *.bak", "{1} hinzugefügt, {2} geändert, {3} gelöscht, {4} neue Sicherung(en) *.bak", "{1} añadido(s), {2} modificado(s), {3} eliminado(s), {4} copia(s) de seguridad nueva(s) *.bak"],
    ["This was a simulation: nothing was written.", "C'était une simulation : rien n'a été écrit.", "Dies war eine Simulation: Es wurde nichts geschrieben.", "Era una simulación: no se ha escrito nada."],
    ["The patch will ask before overwriting: {1}", "Le patch demandera avant d'écraser : {1}", "Der Patch fragt vor dem Überschreiben: {1}", "El parche preguntará antes de sobrescribir: {1}"],
    ["The patch will ask before overwriting {1} file(s).", "Le patch demandera avant d'écraser {1} fichier(s).", "Der Patch fragt, bevor er {1} Datei(en) überschreibt.", "El parche preguntará antes de sobrescribir {1} archivo(s)."],
    ["The registry changes above are not simulated: this result may differ.", "Les changements du registre ci-dessus ne sont pas simulés : ce résultat peut différer.", "Die obigen Registrierungsänderungen werden nicht simuliert: Dieses Ergebnis kann abweichen.", "Los cambios del registro anteriores no se simulan: este resultado puede variar."],
    ["Run: {1}{2}", "Lancer : {1}{2}", "Ausführen: {1}{2}", "Ejecutar: {1}{2}"],
    ["Start: {1}", "Démarrer : {1}", "Starten: {1}", "Iniciar: {1}"],
    ["Start: {1}, then change its memory ({2} patch(es), not checked)", "Démarrer : {1}, puis modifier sa mémoire ({2} patch(s), non vérifié(s))", "Starten: {1}, dann den Speicher ändern ({2} Patch(es), nicht geprüft)", "Iniciar: {1}, y modificar su memoria ({2} parche(s), sin comprobar)"],
    ["Dates changed: {1}", "Dates changées : {1}", "Datum geändert: {1}", "Fechas cambiadas: {1}"],
    ["Registry key: {1}", "Clé du registre : {1}", "Registrierungsschlüssel: {1}", "Clave del registro: {1}"],
    ["Registry key deleted: {1}", "Clé du registre supprimée : {1}", "Registrierungsschlüssel gelöscht: {1}", "Clave del registro eliminada: {1}"],
    ["Registry value: {1}\\{2} = {3}", "Valeur du registre : {1}\\{2} = {3}", "Registrierungswert: {1}\\{2} = {3}", "Valor del registro: {1}\\{2} = {3}"],
    ["Registry value deleted: {1}\\{2}", "Valeur du registre supprimée : {1}\\{2}", "Registrierungswert gelöscht: {1}\\{2}", "Valor del registro eliminado: {1}\\{2}"],
    ["(default)", "(par défaut)", "(Standard)", "(predeterminado)"],

    // Restauration
    ["Restored: {1}", "Restauré : {1}", "Wiederhergestellt: {1}", "Restaurado: {1}"],
    ["Removed: {1}", "Enlevé : {1}", "Entfernt: {1}", "Quitado: {1}"],
    ["Moved back: {1}", "Remis à sa place : {1}", "Zurückverschoben: {1}", "Devuelto a su sitio: {1}"],
    ["Folder removed: {1}", "Dossier enlevé : {1}", "Ordner entfernt: {1}", "Carpeta quitada: {1}"],
    ["Not added by this patch, kept: {1}", "Pas ajouté par ce patch, gardé : {1}", "Nicht von diesem Patch hinzugefügt, behalten: {1}", "No añadido por este parche, conservado: {1}"],
    ["No backup found for {1}", "Aucune sauvegarde trouvée pour {1}", "Keine Sicherung gefunden für {1}", "No se ha encontrado copia de seguridad de {1}"],
    ["Changed since the patch, not removed: {1}", "Modifié depuis le patch, pas enlevé : {1}", "Seit dem Patch geändert, nicht entfernt: {1}", "Modificado después del parche, no quitado: {1}"],
    ["Exported to a folder you chose, remove it yourself: {1}", "Exporté dans un dossier que vous avez choisi, à enlever vous-même : {1}", "In einen von Ihnen gewählten Ordner exportiert, bitte selbst entfernen: {1}", "Exportado a una carpeta elegida por usted, quítelo usted mismo: {1}"],
    ["Files moved in a loop can't be moved back: {1}", "Les fichiers déplacés dans une boucle ne peuvent pas être remis à leur place : {1}", "In einer Schleife verschobene Dateien können nicht zurückverschoben werden: {1}", "Los archivos movidos en un bucle no se pueden devolver a su sitio: {1}"],
    ["Registry changes can't be restored.", "Les changements du registre ne peuvent pas être restaurés.", "Registrierungsänderungen können nicht rückgängig gemacht werden.", "Los cambios del registro no se pueden restaurar."],
    ["Restore can't be simulated.", "La restauration ne peut pas être simulée.", "Die Wiederherstellung kann nicht simuliert werden.", "La restauración no se puede simular."],
    ["Can't restore {1}: {2}", "Impossible de restaurer {1} : {2}", "{1} kann nicht wiederhergestellt werden: {2}", "No se puede restaurar {1}: {2}"],
    ["Can't move back {1}", "Impossible de remettre {1} à sa place", "{1} kann nicht zurückverschoben werden", "No se puede devolver {1} a su sitio"],
    ["Can't move back {1}: {2}", "Impossible de remettre {1} à sa place : {2}", "{1} kann nicht zurückverschoben werden: {2}", "No se puede devolver {1} a su sitio: {2}"],
    ["Can't put back a file, its content is kept in {1}", "Impossible de remettre un fichier, son contenu est gardé dans {1}", "Eine Datei kann nicht zurückgesetzt werden, ihr Inhalt bleibt in {1}", "No se puede reponer un archivo, su contenido se conserva en {1}"],
    ["The restore failed: every file was put back as it was before.", "La restauration a échoué : chaque fichier a été remis comme avant.", "Die Wiederherstellung ist fehlgeschlagen: Alle Dateien sind wieder wie zuvor.", "La restauración ha fallado: todos los archivos han quedado como antes."],
    ["The restore failed, and some files could not be put back.", "La restauration a échoué, et certains fichiers n'ont pas pu être remis comme avant.", "Die Wiederherstellung ist fehlgeschlagen, und einige Dateien konnten nicht zurückgesetzt werden.", "La restauración ha fallado y algunos archivos no se han podido reponer."],
    ["Can't write in {1}: Restore will not know what was added there.", "Impossible d'écrire dans {1} : Restaurer ne saura pas ce qui y a été ajouté.", "In {1} kann nicht geschrieben werden: Die Wiederherstellung wird nicht wissen, was dort hinzugefügt wurde.", "No se puede escribir en {1}: la restauración no sabrá qué se ha añadido allí."],

    // Fichiers
    ["File: {1}", "Fichier : {1}", "Datei: {1}", "Archivo: {1}"],
    ["File not found: {1}", "Fichier introuvable : {1}", "Datei nicht gefunden: {1}", "Archivo no encontrado: {1}"],
    ["File not found: {1} - please select it.", "Fichier introuvable : {1} - veuillez le sélectionner.", "Datei nicht gefunden: {1} - bitte auswählen.", "Archivo no encontrado: {1} - selecciónelo."],
    ["Folder not found: {1}", "Dossier introuvable : {1}", "Ordner nicht gefunden: {1}", "Carpeta no encontrada: {1}"],
    ["Unknown variable: %{1}%", "Variable inconnue : %{1}%", "Unbekannte Variable: %{1}%", "Variable desconocida: %{1}%"],
    ["This system folder was not found.", "Ce dossier du système est introuvable.", "Dieser Systemordner wurde nicht gefunden.", "No se ha encontrado esta carpeta del sistema."],
    ["No folder was found for %{1}%.", "Aucun dossier trouvé pour %{1}%.", "Kein Ordner gefunden für %{1}%.", "No se ha encontrado ninguna carpeta para %{1}%."],
    ["No folder selected.", "Aucun dossier sélectionné.", "Kein Ordner ausgewählt.", "No se ha seleccionado ninguna carpeta."],
    ["No export path selected.", "Aucun chemin d'export sélectionné.", "Kein Exportpfad ausgewählt.", "No se ha seleccionado ninguna ruta de exportación."],
    ["{1} is not in {2}", "{1} n'est pas dans {2}", "{1} ist nicht in {2}", "{1} no está en {2}"],
    ["Not a folder: {1}", "Pas un dossier : {1}", "Kein Ordner: {1}", "No es una carpeta: {1}"],
    ["Not a file: {1}", "Pas un fichier : {1}", "Keine Datei: {1}", "No es un archivo: {1}"],
    ["No file name: {1}", "Pas de nom de fichier : {1}", "Kein Dateiname: {1}", "Falta el nombre del archivo: {1}"],
    ["Too many files named {1}", "Trop de fichiers nommés {1}", "Zu viele Dateien mit dem Namen {1}", "Demasiados archivos con el nombre {1}"],
    ["Can't read {1}", "Impossible de lire {1}", "{1} kann nicht gelesen werden", "No se puede leer {1}"],
    ["Can't access {1}", "Impossible d'accéder à {1}", "Kein Zugriff auf {1}", "No se puede acceder a {1}"],
    ["Can't write {1}: {2}", "Impossible d'écrire {1} : {2}", "{1} kann nicht geschrieben werden: {2}", "No se puede escribir {1}: {2}"],
    ["No write access in {1}", "Pas d'accès en écriture dans {1}", "Kein Schreibzugriff in {1}", "Sin permiso de escritura en {1}"],
    ["access denied or disk full", "accès refusé ou disque plein", "Zugriff verweigert oder Datenträger voll", "acceso denegado o disco lleno"],
    ["Backup: {1}", "Sauvegarde : {1}", "Sicherung: {1}", "Copia de seguridad: {1}"],
    ["Can't create the backup file {1} (write protected folder?)", "Impossible de créer la sauvegarde {1} (dossier protégé en écriture ?)", "Die Sicherung {1} kann nicht erstellt werden (schreibgeschützter Ordner?)", "No se puede crear la copia de seguridad {1} (¿carpeta protegida contra escritura?)"],
    ["Too many backup files.", "Trop de sauvegardes.", "Zu viele Sicherungen.", "Demasiadas copias de seguridad."],
    ["Exported: {1}", "Exporté : {1}", "Exportiert: {1}", "Exportado: {1}"],
    ["Exported: {1} file(s) to {2}", "Exporté : {1} fichier(s) dans {2}", "Exportiert: {1} Datei(en) nach {2}", "Exportado: {1} archivo(s) en {2}"],
    ["Already there, kept: {1}", "Déjà présent, gardé : {1}", "Bereits vorhanden, behalten: {1}", "Ya existe, conservado: {1}"],
    ["Already up to date: {1}", "Déjà à jour : {1}", "Bereits aktuell: {1}", "Ya está actualizado: {1}"],
    ["Not overwritten: {1}", "Pas écrasé : {1}", "Nicht überschrieben: {1}", "No sobrescrito: {1}"],
    ["Nothing exported: {1} file(s) not overwritten.", "Rien n'a été exporté : {1} fichier(s) non écrasé(s).", "Nichts exportiert: {1} Datei(en) nicht überschrieben.", "No se ha exportado nada: {1} archivo(s) no sobrescrito(s)."],
    ["{1} file(s) already there, kept.", "{1} fichier(s) déjà présent(s), gardé(s).", "{1} Datei(en) bereits vorhanden, behalten.", "{1} archivo(s) ya existente(s), conservado(s)."],
    ["{1} file(s) not exported.", "{1} fichier(s) non exporté(s).", "{1} Datei(en) nicht exportiert.", "{1} archivo(s) no exportado(s)."],
    ["Invalid path in the folder: {1}", "Chemin invalide dans le dossier : {1}", "Ungültiger Pfad im Ordner: {1}", "Ruta no válida en la carpeta: {1}"],
    ["Couldn't apply file attributes: {1}", "Impossible d'appliquer les attributs du fichier : {1}", "Dateiattribute konnten nicht gesetzt werden: {1}", "No se han podido aplicar los atributos del archivo: {1}"],
    ["Deleted: {1}", "Supprimé : {1}", "Gelöscht: {1}", "Eliminado: {1}"],
    ["Can't delete {1}", "Impossible de supprimer {1}", "{1} kann nicht gelöscht werden", "No se puede eliminar {1}"],
    ["Can't delete {1}: {2}", "Impossible de supprimer {1} : {2}", "{1} kann nicht gelöscht werden: {2}", "No se puede eliminar {1}: {2}"],
    ["Moved: {1} -> {2}", "Déplacé : {1} -> {2}", "Verschoben: {1} -> {2}", "Movido: {1} -> {2}"],
    ["Can't move {1}: {2}", "Impossible de déplacer {1} : {2}", "{1} kann nicht verschoben werden: {2}", "No se puede mover {1}: {2}"],
    ["Copied, but can't delete {1}: {2}", "Copié, mais impossible de supprimer {1} : {2}", "Kopiert, aber {1} kann nicht gelöscht werden: {2}", "Copiado, pero no se puede eliminar {1}: {2}"],
    ["Source and destination are the same file.", "La source et la destination sont le même fichier.", "Quelle und Ziel sind dieselbe Datei.", "El origen y el destino son el mismo archivo."],
    ["File time read: {1}", "Dates lues : {1}", "Dateidatum gelesen: {1}", "Fechas leídas: {1}"],
    ["File time written: {1}", "Dates écrites : {1}", "Dateidatum geschrieben: {1}", "Fechas escritas: {1}"],
    ["No file time was read as '{1}'.", "Aucune date n'a été lue sous le nom '{1}'.", "Es wurde kein Dateidatum als '{1}' gelesen.", "No se ha leído ninguna fecha con el nombre '{1}'."],
    ["{1} file(s) found.", "{1} fichier(s) trouvé(s).", "{1} Datei(en) gefunden.", "{1} archivo(s) encontrado(s)."],
    ["No more files.", "Plus de fichiers.", "Keine weiteren Dateien.", "No hay más archivos."],
    ["Stopped by the patch script.", "Arrêté par le script du patch.", "Vom Patch-Skript beendet.", "Detenido por el script del parche."],
    ["Endless loop in the patch script - stopped.", "Boucle sans fin dans le script du patch - arrêt.", "Endlosschleife im Patch-Skript - abgebrochen.", "Bucle sin fin en el script del parche - detenido."],

    // Tests et patchs
    ["different filesize.", "taille différente.", "andere Dateigröße.", "tamaño diferente."],
    ["different CRC32.", "CRC32 différent.", "anderer CRC32-Wert.", "CRC32 diferente."],
    ["different MD5.", "MD5 différent.", "anderer MD5-Wert.", "MD5 diferente."],
    ["invalid pattern.", "motif invalide.", "ungültiges Muster.", "patrón no válido."],
    ["pattern not found.", "motif introuvable.", "Muster nicht gefunden.", "patrón no encontrado."],
    ["no write access.", "pas d'accès en écriture.", "kein Schreibzugriff.", "sin permiso de escritura."],
    ["can't be read.", "illisible.", "nicht lesbar.", "no se puede leer."],
    ["Not a PE or ELF file.", "Pas un fichier PE ou ELF.", "Keine PE- oder ELF-Datei.", "No es un archivo PE o ELF."],
    ["Not a PE file: checksum ignored.", "Pas un fichier PE : somme de contrôle ignorée.", "Keine PE-Datei: Prüfsumme ignoriert.", "No es un archivo PE: suma de comprobación ignorada."],
    ["New filesize is too big.", "La nouvelle taille est trop grande.", "Die neue Dateigröße ist zu groß.", "El nuevo tamaño es demasiado grande."],
    ["Invalid offset: {1}", "Offset invalide : {1}", "Ungültiger Offset: {1}", "Offset no válido: {1}"],
    ["Wrong filesize: this is not the expected version.", "Mauvaise taille : ce n'est pas la version attendue.", "Falsche Dateigröße: Dies ist nicht die erwartete Version.", "Tamaño incorrecto: no es la versión esperada."],
    ["Wrong CRC32: this is not the expected version.", "Mauvais CRC32 : ce n'est pas la version attendue.", "Falscher CRC32-Wert: Dies ist nicht die erwartete Version.", "CRC32 incorrecto: no es la versión esperada."],
    ["Wrong byte at {1}: {2} instead of {3}", "Mauvais octet à {1} : {2} au lieu de {3}", "Falsches Byte bei {1}: {2} statt {3}", "Byte incorrecto en {1}: {2} en lugar de {3}"],
    ["{1} byte(s) patched.", "{1} octet(s) modifié(s).", "{1} Byte(s) gepatcht.", "{1} byte(s) modificado(s)."],
    ["Already patched.", "Déjà patché.", "Bereits gepatcht.", "Ya está parcheado."],
    ["already patched.", "déjà patché.", "bereits gepatcht.", "ya está parcheado."],
    ["patched", "patché", "gepatcht", "parcheado"],
    ["patched{1}{2}", "patché{1}{2}", "gepatcht{1}{2}", "parcheado{1}{2}"],
    ["not found.", "introuvable.", "nicht gefunden.", "no encontrado."],
    ["invalid.", "invalide.", "ungültig.", "no válido."],
    ["no input.", "aucune saisie.", "keine Eingabe.", "sin entrada."],
    ["Pattern #{1}: ", "Motif n°{1} : ", "Muster Nr. {1}: ", "Patrón n.º {1}: "],
    ["Text #{1}: ", "Texte n°{1} : ", "Text Nr. {1}: ", "Texto n.º {1}: "],
    ["Patch #{1}: ", "Patch n°{1} : ", "Patch Nr. {1}: ", "Parche n.º {1}: "],
    ["{1} match(es) patched.", "{1} occurrence(s) modifiée(s).", "{1} Treffer gepatcht.", "{1} coincidencia(s) modificada(s)."],
    ["The new text can't be stored in the encoding of this file.", "Le nouveau texte ne peut pas être enregistré dans l'encodage de ce fichier.", "Der neue Text kann in der Kodierung dieser Datei nicht gespeichert werden.", "El texto nuevo no se puede guardar en la codificación de este archivo."],
    ["empty search text", "texte à chercher vide", "leerer Suchtext", "texto de búsqueda vacío"],
    ["invalid regular expression: {1}", "expression régulière invalide : {1}", "ungültiger regulärer Ausdruck: {1}", "expresión regular no válida: {1}"],
    ["regular expression too complex for this file", "expression régulière trop complexe pour ce fichier", "regulärer Ausdruck zu komplex für diese Datei", "expresión regular demasiado compleja para este archivo"],
    ["unsupported regular expression", "expression régulière non prise en charge", "nicht unterstützter regulärer Ausdruck", "expresión regular no admitida"],

    // Programmes et mémoire
    ["Executed: {1}", "Exécuté : {1}", "Ausgeführt: {1}", "Ejecutado: {1}"],
    ["Can't execute {1}: {2}", "Impossible d'exécuter {1} : {2}", "{1} kann nicht ausgeführt werden: {2}", "No se puede ejecutar {1}: {2}"],
    ["Started: {1}", "Démarré : {1}", "Gestartet: {1}", "Iniciado: {1}"],
    ["Can't start {1}: {2}", "Impossible de démarrer {1} : {2}", "{1} kann nicht gestartet werden: {2}", "No se puede iniciar {1}: {2}"],
    ["The program ended before it was patched.", "Le programme s'est arrêté avant d'être patché.", "Das Programm wurde beendet, bevor es gepatcht wurde.", "El programa ha terminado antes de ser parcheado."],
    ["ended at once", "arrêté aussitôt", "sofort beendet", "ha terminado enseguida"],
    ["not a Linux program (ELF)", "pas un programme Linux (ELF)", "kein Linux-Programm (ELF)", "no es un programa de Linux (ELF)"],
    ["library not loaded: {1}", "bibliothèque non chargée : {1}", "Bibliothek nicht geladen: {1}", "biblioteca no cargada: {1}"],
    ["can't write to the memory.", "impossible d'écrire dans la mémoire.", "Speicher kann nicht beschrieben werden.", "no se puede escribir en la memoria."],
    ["invalid address.", "adresse invalide.", "ungültige Adresse.", "dirección no válida."],
    ["wrong bytes at {1}.", "mauvais octets à {1}.", "falsche Bytes bei {1}.", "bytes incorrectos en {1}."],

    // Windows et registre
    ["This is not Windows.", "Ce n'est pas Windows.", "Dies ist nicht Windows.", "Esto no es Windows."],
    ["Windows version OK", "Version de Windows OK", "Windows-Version OK", "Versión de Windows OK"],
    ["Wrong Windows version.", "Mauvaise version de Windows.", "Falsche Windows-Version.", "Versión de Windows incorrecta."],
    ["Wrong Windows edition.", "Mauvaise édition de Windows.", "Falsche Windows-Edition.", "Edición de Windows incorrecta."],
    ["Wrong processor architecture.", "Mauvaise architecture du processeur.", "Falsche Prozessorarchitektur.", "Arquitectura del procesador incorrecta."],
    ["There is no registry on this system.", "Ce système n'a pas de registre.", "Dieses System hat keine Registrierung.", "Este sistema no tiene registro."],
    ["no registry", "pas de registre", "keine Registrierung", "sin registro"],
    ["{1}: registry value not found.", "{1} : valeur du registre introuvable.", "{1}: Registrierungswert nicht gefunden.", "{1}: valor del registro no encontrado."],
    ["Registry check OK", "Test du registre OK", "Registrierungsprüfung OK", "Comprobación del registro OK"],
    ["Registry check failed: {1}", "Échec du test du registre : {1}", "Registrierungsprüfung fehlgeschlagen: {1}", "La comprobación del registro ha fallado: {1}"],
    ["Registry patch: {1}", "Patch du registre : {1}", "Registrierungs-Patch: {1}", "Parche del registro: {1}"],
    ["Registry patched.", "Registre modifié.", "Registrierung gepatcht.", "Registro modificado."],
    ["unknown root key", "clé racine inconnue", "unbekannter Stammschlüssel", "clave raíz desconocida"],
    ["a root key can't be deleted", "une clé racine ne peut pas être supprimée", "ein Stammschlüssel kann nicht gelöscht werden", "una clave raíz no se puede eliminar"],
    ["line {1}: {2}", "ligne {1} : {2}", "Zeile {1}: {2}", "línea {1}: {2}"],
    ["missing REGEDIT4 header", "en-tête REGEDIT4 absent", "REGEDIT4-Kopfzeile fehlt", "falta la cabecera REGEDIT4"],
    ["']' expected", "']' attendu", "']' erwartet", "se esperaba ']'"],
    ["'=' expected", "'=' attendu", "'=' erwartet", "se esperaba '='"],
    ["':' expected", "':' attendu", "':' erwartet", "se esperaba ':'"],
    ["empty key", "clé vide", "leerer Schlüssel", "clave vacía"],
    ["value outside of a key", "valeur en dehors d'une clé", "Wert außerhalb eines Schlüssels", "valor fuera de una clave"],
    ["value name expected", "nom de valeur attendu", "Wertname erwartet", "se esperaba el nombre de un valor"],
    ["unterminated string", "texte non terminé", "nicht abgeschlossene Zeichenfolge", "texto sin terminar"],
    ["invalid dword", "dword invalide", "ungültiges dword", "dword no válido"],
    ["invalid type", "type invalide", "ungültiger Typ", "tipo no válido"],
    ["invalid hex data", "données hexadécimales invalides", "ungültige Hexadezimaldaten", "datos hexadecimales no válidos"],
    ["unknown value type", "type de valeur inconnu", "unbekannter Werttyp", "tipo de valor desconocido"],
];
