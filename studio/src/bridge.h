// Le moteur Rust vu du C++ : crates/rustine/src/bridge.rs. Un seul fil d'exécution.
#pragma once
#include <cstddef>
#include <cstdint>

extern "C" {
struct RqStudio;

// Traite la ligne de commande. -1 : ouvrir la fenêtre ; sinon le code de sortie.
int32_t rq_start();

// Dossier des réglages et des données ; vide : ceux de l'utilisateur.
RqStudio* rq_new(const char* dir, size_t length);
void rq_free(RqStudio*);

// Commande et réponse en JSON, ou {"error": texte}. La réponse vaut jusqu'à l'appel suivant.
const char* rq_call(RqStudio*, const char* name, size_t nameLength, const char* json, size_t length);
// Pixels 0xAARRGGBB, ou nul ; ils valent jusqu'à l'appel suivant.
const uint32_t* rq_image(RqStudio*, const char* name, size_t nameLength, const char* json, size_t length, int32_t* w, int32_t* h);

// Lignes du patch par offset ouvert dans son formulaire : trop nombreuses pour du JSON.
int32_t rq_offset_count(RqStudio*);
bool rq_offset(RqStudio*, int32_t row, uint64_t* offset, uint8_t* before, uint8_t* after);
}
