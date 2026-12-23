# Feuille de route de Rustine

## Après la 0.2.0

1. [x] Sauts d’*Event* vers un module choisi, qui suivent leur cible quand la liste change.
2. [x] Flèches dans la marge du script, une par saut.
3. [x] Vérifications sur les sauts
   - [x] Boucle sans sortie : un saut en arrière qu’aucun module ni événement ne permet de quitter. Erreur du contrôle.
   - [x] Saut hors limites dans un projet ancien : pas trop nombreux, ramenés au début ou à la fin du script à l’ouverture.
   - [x] *Event* qui ne suit aucun module à résultat, par exemple seulement des *Log Message*. Remarque du contrôle.

## Après la 0.4.0

1. [ ] Restaurer le registre : noter les anciennes valeurs avant de les changer, et les remettre avec *Restore*.
   - Aujourd’hui, *Restore* répond que les changements du registre ne peuvent pas être annulés.
2. [ ] Reprendre une restauration interrompue par une coupure : détecter les copies `*.rustine-undo` au lancement et tout remettre en ordre.
3. [ ] Conserver plusieurs générations de sauvegardes des fichiers modifiés et permettre de choisir celle à restaurer.
4. [ ] Exporter un projet portable en ZIP avec toutes ses ressources.
5. [ ] Essayer sur un vrai Windows
   - [ ] Restaurer pendant que le programme patché tourne.
   - [ ] Choisir un dossier dans la fenêtre du patch.
   - [ ] Enregistrer le journal avec le bouton *Enregistrer*.
