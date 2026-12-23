//! Résultat d'une exécution, tel qu'annoncé à la fin du journal.

use rustine_core::engine::PatchState;
use rustine_core::msg;

pub fn restored(ok: bool, undone: bool) -> String {
    let text = match (ok, undone) {
        (true, _) => msg!("ORIGINAL FILES RESTORED"),
        (_, true) => msg!("RESTORE FAILED, NOTHING CHANGED"),
        _ => msg!("RESTORE INCOMPLETE"),
    };
    format!("--- {text} ---")
}

pub fn patched(simulate: bool, ok: bool, already: bool) -> String {
    let text = match (already, simulate, ok) {
        (true, ..) => msg!("ALREADY APPLIED, NOTHING TO DO"),
        (_, true, true) => msg!("SIMULATION: THE PATCH WOULD SUCCEED"),
        (_, true, false) => msg!("SIMULATION: THE PATCH WOULD FAIL"),
        (_, _, true) => msg!("PATCHING DONE"),
        _ => msg!("PATCHING FAILED"),
    };
    format!("--- {text} ---")
}

/// Vide : rien à annoncer.
pub fn state(s: PatchState) -> String {
    match s {
        PatchState::Applied => msg!("Patch already applied."),
        PatchState::Partial => msg!("Patch partially applied."),
        PatchState::Changed => msg!("Patch applied, but some files have changed since."),
        PatchState::Unknown => String::new(),
    }
}
