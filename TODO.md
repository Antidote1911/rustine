# Feuille de route de Rustine

## Après la 0.2.0

1. [x] Sauts d’*Event* vers un module choisi, qui suivent leur cible quand la liste change.
2. [x] Flèches dans la marge du script, une par saut.
3. [x] Vérifications sur les sauts
   - [x] Boucle sans sortie : un saut en arrière qu’aucun module ni événement ne permet de quitter. Erreur du contrôle.
   - [x] Saut hors limites dans un projet ancien : pas trop nombreux, ramenés au début ou à la fin du script à l’ouverture.
   - [x] *Event* qui ne suit aucun module à résultat, par exemple seulement des *Log Message*. Remarque du contrôle.
