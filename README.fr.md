# Rustine

[English](README.md) | **Français**

[![version](https://img.shields.io/github/v/release/Antidote1911/rustine?label=version&color=35a8c8)](https://github.com/Antidote1911/rustine/releases/latest)
[![téléchargements](https://img.shields.io/github/downloads/Antidote1911/rustine/total?label=t%C3%A9l%C3%A9chargements&color=ff509e)](https://github.com/Antidote1911/rustine/releases)
[![Build](https://github.com/Antidote1911/rustine/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/Antidote1911/rustine/actions/workflows/build.yml)
![systèmes](https://img.shields.io/badge/syst%C3%A8mes-Windows%20%7C%20Linux-6f5bd6)
[![licence](https://img.shields.io/badge/licence-GPL%20v3-blue)](LICENSE)

**Transformez vos modifications d'un jeu ou d'un programme en un petit fichier que tout le monde peut lancer.**

Vous avez fait une traduction, un mod ou une correction ? Avec Rustine, vous fabriquez un *patch* : un petit programme avec sa propre fenêtre,
qui met vos modifications au bon endroit sur l'ordinateur des autres. Ils n'ont rien à installer : ils l'ouvrent et cliquent sur un bouton.

![Le studio Rustine : les étapes du patch à gauche, sa fenêtre au centre, les apparences toutes prêtes à droite](docs/images/studio.fr.png)

## Ce que vous pouvez faire

- **Modifier des fichiers** : une ligne dans un fichier de réglages, ou des données dans un programme.
- **Ajouter des fichiers** : un seul, ou tout un dossier de mods.
- **Viser Windows et Linux** avec le même projet.
- **Donner du style à votre patch** : neuf apparences toutes prêtes, vos images, vos couleurs, des effets animés et de la musique.
- **Essayer sans risque** : une simulation montre ce qui changerait, sans rien écrire.
- **Revenir en arrière** : le patch sauvegarde les fichiers avant de les modifier, et son bouton *Restaurer* les remet en place. Seule exception, le registre de Windows : il n'est pas restauré.

Le studio est en français et en anglais. Pas besoin de savoir programmer.

## Télécharger

Prenez la dernière version sur la **[page de téléchargement](https://github.com/Antidote1911/rustine/releases/latest)** :

| Votre ordinateur | Fichier à choisir |
|---|---|
| **Windows 10 ou 11** | celui qui finit par `-setup.exe`, puis suivez l'installation |
| **Windows, sans installation** | celui qui finit par `-portable.zip` : décompressez-le, puis ouvrez `rustine.exe` |
| **Linux** | celui qui finit par `.AppImage` : autorisez son exécution dans les propriétés du fichier, puis ouvrez-le |

Rustine n'est pas signé : Windows peut afficher un avertissement au premier lancement. Ne le téléchargez que depuis la page ci-dessus.

## Votre premier patch

1. **Choisissez une apparence** sur l'écran d'accueil, puis cliquez sur les textes pour écrire les vôtres.
2. **Ajoutez les étapes** avec *Ajouter*, à gauche : trouver le dossier du jeu, modifier un fichier, ajouter un dossier...
3. **Lisez le panneau Vérifications** : il indique ce qui manque.
4. **Simulez** sur une copie du jeu, avec *Projet > Simuler sur un dossier*.
5. **Cliquez sur Créer le patch**, et partagez le fichier obtenu.

La notice explique chaque étape, avec quinze exemples complets. Elle s'ouvre dans le studio : *Infos > Notice*.

## Besoin d'aide ?

Quelque chose ne marche pas, ou vous avez une idée ? [Ouvrez un ticket](https://github.com/Antidote1911/rustine/issues).

Ne partagez que des modifications que vous avez le droit de partager, et jamais le jeu lui-même.

## Pour aller plus loin

**[Documentation technique](TECHNICAL.fr.md)** : tous les modules, la protection des patchs, la ligne de commande, la compilation.

Rustine est un logiciel libre, sous licence [GPL v3](LICENSE). Il utilise aussi [le travail d'autres personnes](THIRD-PARTY.md).
