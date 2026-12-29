# Rustine : documentation technique

[English](TECHNICAL.md) | **Français** | [Retour à la présentation](README.fr.md)

Studio de création de patchs pour **Linux et Windows**. Il tourne sur les deux, en anglais ou en français (*Infos > Préférences*), et
produit un exécutable autonome par plateforme.
Les projets sont des fichiers `.rustine` et les skins des fichiers `.rustineskin`.

**[Notice](docs/manual.html)** : chaque module expliqué, avec quinze projets d'exemple, en anglais et en français. Elle s'ouvre aussi depuis le studio : *Infos > Notice*.

## À savoir

- Les patchs sont tout en Rust : un seul fichier autonome, sans Qt ni bibliothèque à installer. Le studio utilise Qt 6 pour sa fenêtre ; son moteur est en Rust et contient les modèles de patchs et la notice.
- Les patchs demandent **Windows 10 ou plus récent**, à cause de la bibliothèque standard de Rust.
- Les expressions régulières utilisent `fancy-regex`, avec les mêmes résultats que PCRE2 sur les motifs courants. Sont refusés à la création du patch : la récursion et les appels de sous-motifs (`(?R)`, `(?1)`, `(?&nom)`), `(?|…)`, les verbes (`(*SKIP)`, `(*UTF)`…), `\X` et les propriétés propres à PCRE (`\p{Xan}`). Trois écarts restent silencieux : `\w` ne prend pas les chiffres comme `²`, `a{1, 2}` avec une espace n'est pas une répétition, et `$` ne se place pas entre `\r` et `\n` (`\r?$` laisse donc le `\r` en place).
- Le studio prend d'abord la langue du système, la langue et le thème changent aussitôt, et Ctrl+molette zoome l'aperçu.

## Télécharger

La page [Releases](https://github.com/Antidote1911/rustine/releases) propose :

| Fichier | Pour |
|---|---|
| `Rustine-…-x86_64.AppImage` | Linux x86-64, glibc 2.35 ou plus récente ; à rendre exécutable |
| `Rustine-…-windows-x64-setup.exe` | Windows 10 ou plus récent : installation sans droits d'administrateur, avec au choix une icône sur le bureau et une entrée dans le menu Démarrer |
| `Rustine-…-windows-x64-portable.zip` | Windows, sans installation : à décompresser, tout reste dans le dossier |

Les programmes ne sont pas signés : Windows peut afficher un avertissement au premier lancement. `sha256sum --check SHA256SUMS` vérifie les téléchargements.
Qt est livré avec le studio dans ces trois fichiers.

## Compiler

Il faut Rust 1.99 ou plus récent avec les cibles `x86_64-unknown-linux-musl` et `x86_64-pc-windows-gnu`, et MinGW-w64 pour les patchs Windows. La fenêtre du studio demande CMake, Ninja, un compilateur C++20 et Qt 6.5 ou plus récent (`qt6-base` et `qt6-svg` sous Arch). `QT_DIR=dossier ./build.sh` choisit un autre Qt que celui du système.

```sh
rustup target add x86_64-unknown-linux-musl x86_64-pc-windows-gnu
./build.sh            # target/release/rustine
./build.sh test run   # puis teste et lance ; ./build.sh --help pour le reste
./build.sh install    # dans ~/.local
./build.sh windows    # le studio pour Windows, avec Qt, dans dist/windows
```

Pour Windows et pour l'AppImage, `studio/qt.sh` télécharge le Qt officiel dans `target/qt`, avec `aqt` ou `uv`. La version Windows télécharge aussi llvm-mingw et demande la cible `x86_64-pc-windows-gnullvm`.

Les tests utilisent Wine, upx, xvfb et qemu-user s'ils sont présents. Avec qemu-user, ils vérifient qu'un patch Linux marche sur un processeur sans AVX.

## Le studio

Tout est visible dans une seule fenêtre :

- **Script du patch** : les modules, dans l'ordre d'exécution ; double-clic pour modifier, glisser pour déplacer, corbeille pour enlever, Ctrl+Z pour annuler. Une flèche dans la marge montre chaque saut d'un *Event*.
- **Au centre** : la fenêtre du patch, modifiable sur place. **Apparence** : son aspect.
- **Sortie** : musique, icône, plateformes, protection et compression.
- **Vérifications** : ce qui empêche de créer le patch, mis à jour en direct (double-clic : modifier le module), et les patchs créés.

## Fenêtre du patch

Le panneau central est un éditeur visuel : il montre le patch tel qu'il sera.

- **Neuf apparences** sont disponibles dans le studio. Neon, Ember, Matrix et Overdrive utilisent le rendu rétro. Pro Light, Pro Dark, Inferno, Industrial et Sakura utilisent le rendu moderne.
- **Inferno** présente un démon cornu sous une éclipse rouge et un rubis ailé. **Overdrive** associe une ville nocturne en pixel art à un éclair ailé. **Sakura** associe le mont Fuji et les cerisiers en fleurs à un emblème floral. Ces trois modèles remplacent le fond et le logo du projet par leurs propres images. Ctrl+Z rétablit l’apparence précédente.
- **Rendu** permet de choisir *Rétro* ou *Moderne* indépendamment des effets de fond et des barres lumineuses. Le projet et le skin conservent ce choix.
- En mode *Moderne*, ajustez le rayon des coins, l’intensité de l’ombre, la marge intérieure des informations et du journal, et l’espacement des boutons. Sur les petits blocs, les marges et les écarts sont limités pour préserver la lisibilité.
- **Effets de fond** : étoiles, braises, neige… et sept effets de démo Amiga / Atari ST, calculés sans carte graphique (`crates/rustine-render`) : ville électronique, vallée vectorielle, tunnel, blobs, métamorphoses, rotozoom, balle à damier.
- **Textes** : un clic les modifie sur place, *Tab* passe au suivant. Le message *About* s'ouvre par son bouton.
- **Blocs** : glisser pour déplacer, tirer les bords pour redimensionner, flèches pour ajuster, *Suppr* pour masquer.
  Ils s'aimantent entre eux, sauf avec *Alt*. Les informations et les boutons ne se masquent pas.
- **Taille de la fenêtre** : tirer son bord droit, son bord bas ou le coin (360 x 300 à 1200 x 900) ; les blocs suivent.
- **Couleurs, effet de fond, images** (fond et logo) dans le panneau *Look*. Ctrl+Z annule.
- **Images → Exporter les images des modèles** crée un dossier `Rustine-skins` avec les six PNG des modèles illustrés. Chaque fond et chaque logo transparent est un fichier séparé, sans texte ni effets animés. Modifiez le PNG dans Photoshop, GIMP ou un autre éditeur, puis chargez-le avec *Fond* ou *Logo*. Un nouvel export crée un dossier numéroté pour préserver vos retouches.
  Pour travailler à plus grande échelle, téléchargez les [six originaux en haute résolution](https://github.com/Antidote1911/rustine/releases/download/v0.5.0/Rustine-skins-HD.zip).
- **Mes skins** : enregistre l'apparence, images comprises, dans un fichier `.rustineskin` à réutiliser ou à partager.

### Outils du studio

- **Accueil** affiche les projets récents et les neuf modèles. Décochez *Afficher au démarrage* pour ouvrir directement le studio. Le menu *Affichage* permet de rouvrir l’accueil, de passer au thème clair et de personnaliser les raccourcis.
- **Sélection** affiche les coordonnées et les dimensions du bloc actif. Le verrouillage empêche les déplacements et redimensionnements. Utilisez Ctrl+clic puis *Organiser* pour aligner plusieurs blocs. Pour les répartir, sélectionnez au moins trois blocs et laissez assez de place sur l’axe choisi.
- **Dupliquer** ajoute une copie graphique fixe, sans interaction, dans la limite de 26 copies par skin. Suppr libère l’emplacement. Le zoom de 50 à 200 % ne change pas la résolution. Pour échantillonner une couleur, choisissez la cible dans *Pipette*, puis cliquez dans l’aperçu. Échap annule.
- **Calques** affiche les éléments du premier plan vers le fond. Choisissez un calque puis utilisez *Monter*, *Descendre*, *Renommer*, *Visible* ou *Verrouillé*. Les boutons restent au premier plan. Le bloc d’informations et les boutons restent visibles. Les modifications sont validées ensemble.
- **Bibliothèque de polices** en mode moderne affiche les polices installées et permet de prévisualiser un fichier TTF ou OTF avant validation. La taille nominale va de 8 à 16 px et la graisse de 100 à 900. Le rendu peut simuler les graisses absentes. La bibliothèque locale mémorise le chemin des fichiers importés. Retirer une police de la bibliothèque conserve le fichier. Le studio intègre les glyphes dans des cellules fixes, avec repli sur Adwaita Mono pour les caractères manquants. Vérifiez que la licence autorise cette intégration. Le fichier de police original reste sur la machine du créateur.
- **Barre de progression** s’affiche dans l’onglet *Journal* pendant l’exécution du patch. Elle indique l’opération en cours et avance à chaque module, mais aussi à l’intérieur des modules longs : chaque motif d’une recherche et remplacement, chaque fichier d’une boucle *Find Next File*. Réglez sa position en haut ou en bas, son style plein, rayé ou en segments, sa hauteur de 2 à 24 px, les couleurs du remplissage et du fond, et le texte affiché : opération, pourcentage, les deux ou rien. Si le panneau est trop petit, le texte disparaît d’abord, puis la barre. Elle se termine sur *Terminé* ou *Échec* dans la langue du patch. Elle fonctionne en rendu rétro comme moderne.
- **Personnaliser les boutons** règle le libellé, le symbole, la couleur, le remplissage et les dimensions des quatre boutons principaux. *Auto* utilise l’espace disponible. Un libellé vide suit la langue du système, comme les confirmations. Les quatre langues disponibles sont le français, l’anglais, l’allemand et l’espagnol. Le journal, la barre de progression et les questions du terminal suivent aussi cette langue. Les textes du projet restent tels que vous les avez écrits, et les erreurs venues du système d’exploitation sont affichées comme il les donne. Pour un journal en anglais sous Linux, lancez le patch avec `LC_ALL=C`.
- Les trois colonnes *Survol*, *Appuyé* et *Désactivé* règlent chaque état séparément. Un clic droit rétablit la couleur automatique. Dans *Tester l’aperçu*, cochez *Simuler les boutons désactivés* pour contrôler le résultat.
- **Couleurs → Dégradé** permet de choisir l’orientation (0° vers la droite, 90° vers le bas), d’ajouter des points et de modifier leur couleur, leur position et leur opacité. Une zone transparente laisse voir la couleur des panneaux ou l’image de fond si la superposition est activée. La fenêtre reste opaque.
- **Projet → Versions du projet** restaure dans l’éditeur l’une des dix dernières versions enregistrées avant remplacement du fichier. Les versions sont locales, associées au chemin du projet. Ctrl+Z annule la restauration. Elles sont distinctes des fichiers de sauvegarde `.bak`.
- **Projet → Nouveau à partir d’un modèle** crée un projet vide avec un skin et des textes à compléter.
- **Mes skins → Galerie de skins** réunit les skins intégrés et personnels. Recherchez un nom ou une catégorie, filtrez par style ou par origine et marquez vos favoris. *Catégorie* attribue un classement personnel, effaçable en laissant le nom vide. Le studio conserve les favoris et le classement localement. Importer conserve le fichier source et crée une copie numérotée en cas de doublon.
- **Grille (8 px)** affiche des repères magnétiques. Maintenir Alt suspend l’aimantation.
- **Exporter en PNG** capture l’image courante à la résolution du patch, sans grille ni poignées.
- **Tester l’aperçu** ouvre une maquette animée. Sélectionnez la langue du système, le français, l’anglais, l’allemand ou l’espagnol. Les libellés, les confirmations et le journal fictif changent immédiatement. Les textes personnalisés et le projet restent intacts. Aucun module ne s’exécute.
- **Ctrl+Z et Ctrl+Y** parcourent les modifications du projet, y compris les textes validés, les skins et la liste des modules. L’historique est limité à 40 étapes et réduit pour les projets volumineux.

## Protection du patch

Case **Protéger le patch (Ed25519)** du panneau *Sortie*, activable comme UPX et cumulable avec lui. Elle réunit :

- **Signature Ed25519** : une paire de clés par patch ; la clé publique est intégrée, tout le fichier est signé. Au lancement, le patch relit ses octets et **refuse de tourner si un seul a changé** (octets ciblés, textes, icône, code).
- **Chiffrement du script** (ChaCha20 + masquage par position + diffusion chaînée nourrie par le clair) : les fichiers ciblés et les motifs d'octets ne sont plus lisibles dans un éditeur hexa ni par `strings`, et un octet ne se déchiffre pas sans tous les précédents.
- **Anti-débogage sournois** (Linux `TracerPid`, Windows `IsDebuggerPresent`) : sous débogueur, le patch s'ouvre mais son script est silencieusement vidé — il ne modifie rien, sans message ni erreur d'intégrité.
- **Empreinte SHA-256** affichée dans *Vérifications*, à publier pour que l'utilisateur confirme qu'il a l'original.

Limites, assumées : c'est de la **détection**, pas de l'impossibilité. Solide contre un éditeur hexa ou un éditeur de ressources ; un rétro-ingénieur déterminé peut neutraliser ces contrôles, car le code finit par tourner chez lui.

## Modules

| Module | Rôle |
|---|---|
| Offset Patch | octets à des positions fixes (fichier, VA ou RVA ; PE et ELF), comparaison de fichiers, taille et CRC32 |
| Search & Replace Patch | patterns à jokers `??`, toutes les occurrences ou la n-ième, génération par comparaison |
| Text Patch | texte ou expression régulière, encodage et fins de ligne conservés |
| Attached File | extrait un fichier vers la destination choisie, puis l'exécute au besoin |
| Attached Folder | extrait un dossier entier, avec ses sous-dossiers |
| Set Folder | cherche un dossier (chemin, dossier du système, registre, question) et le garde dans une variable |
| File Check | existence, écriture, taille, CRC32, MD5, signature |
| Registry Patch / Check / Get Registry Paths | registre, Windows seulement |
| Event | selon le résultat du module précédent : arrêter, ou aller à un autre module ; le saut suit sa cible quand la liste change ; une boucle sans sortie est refusée |
| Delete File, Move File | supprime, renomme ou déplace un fichier |
| File Time | copie les dates d'un fichier sur un autre |
| Find Next File | donne un fichier après l'autre dans une variable ; avec *Event*, une boucle |
| Log Message | écrit dans le journal du patch |
| Check Windows Version | version, édition, processeur ; échoue sous Linux |
| Loader | lance un programme et le modifie en mémoire, sans toucher au fichier |

Variables dans les chemins : celles du système (`%windir%`, `%HOME%`...), celles de *Get Registry Paths* et de *Set Folder*, et
`%rustine_last_file%`, `%rustine_last_path%`, `%rustine_cmd_var%`.

### Patch déjà appliqué

À l'ouverture, le patch inspecte les fichiers sans rien écrire ni poser de question, et l'annonce s'il est déjà appliqué, appliqué en partie, ou si des
fichiers ont changé depuis. Relancé alors qu'il est déjà appliqué, il ne refait rien et finit par « DÉJÀ APPLIQUÉ, RIEN À FAIRE » (code de sortie 0).
Dans le doute, il n'annonce rien : plusieurs copies patchées dans des dossiers choisis à la main, texte à saisir, sauvegardes `.bak` effacées pour un patch de texte, plus de 1 Go à lire.
Un patch qui lance un programme est toujours exécuté.

### Destination des fichiers joints

*Attached File* et *Attached Folder* exportent dans le dossier du patch, à côté d'une cible, dans un dossier du système (AppData, Documents, Bureau... et leur équivalent
Linux), dans le dossier d'une variable, dans un dossier choisi par l'utilisateur (une seule question pour tous les fichiers), ou vers un chemin libre.
Les sous-dossiers sont créés au besoin. Une variable inconnue dans le chemin fait échouer le module.

Si le fichier existe déjà, le patch peut demander, écraser, garder l'existant, exporter sous un autre nom (`fichier (1).txt`), ou écraser seulement si le
contenu est différent. Pour un dossier, la question n'est posée qu'une fois.

*Set Folder* essaie ses pistes dans l'ordre et garde la première qui existe et contient le fichier témoin, par exemple `game.exe`. Sinon, il peut demander
le dossier. Les autres modules écrivent ensuite `%game%/mods/x.pak`. En cas d'échec, *Event* prend le relais.

## Simuler

`/simulate` ouvre le patch en mode simulation : le bouton *Appliquer* devient *Simuler* et rien n'est écrit. Le journal finit par la liste des fichiers
ajoutés, modifiés et supprimés, des dossiers créés, et de ce qui n'est pas simulé : programmes lancés, registre, dates. L'accès en écriture aux dossiers est
vérifié, sauf si le patch doit encore demander les droits d'administrateur. Avec `/silent`, la liste s'affiche dans le terminal.

Dans le studio, **Projet → Simuler sur un dossier** (Ctrl+F9) essaie le projet en cours sur un dossier, avec le patch Linux.

## Restaurer

Le bouton **Restore** du patch remet les fichiers modifiés à partir de leur sauvegarde `.bak` la plus récente, puis la retire.
Les fichiers ajoutés sont enlevés s'ils n'ont pas changé. Le patch sauvegarde toujours un fichier avant d'y toucher. Le registre n'est pas restauré.

Si la restauration échoue en route (accès refusé, disque plein, fichier verrouillé, annulation), tout revient comme avant et les sauvegardes restent : on peut
réessayer. Ce qui ne peut pas être restauré, comme un fichier modifié depuis ou une sauvegarde absente, est signalé et n'empêche pas le reste. Pendant
l'opération, des copies `*.rustine-undo` occupent un peu de place à côté des fichiers ; elles ne resteraient qu'après une coupure de courant.

Les dossiers créés par le patch sont enlevés s'ils sont vides. Pour les reconnaître, ainsi que les fichiers ajoutés,
le patch laisse un fichier caché `.rustine-added` dans le dossier de destination. Restore l'enlève.

Le patch mémorise les dossiers et fichiers choisis par l'utilisateur : Restore ne repose pas la question, et enlève aussi les fichiers exportés avec
*select exportpath*. Si plusieurs copies du programme ont été patchées, il demande laquelle restaurer. Ces chemins restent sur l'ordinateur, dans
`~/.local/share/rustine` ou `%LOCALAPPDATA%\rustine` ; ils sont effacés après la restauration. Un patch recréé avec d'autres modules a sa propre mémoire.

Un fichier supprimé ou déplacé revient à sa place, sauf s'il a été déplacé dans une boucle.

## Loader

Le module *Loader* arrête le programme à son point d'entrée, change les octets (motif, ou adresse RVA) dans le programme ou dans une de ses
bibliothèques, puis le laisse partir. Ce qui manque encore est cherché pendant le délai choisi : programme compressé, bibliothèque chargée tard.
Si des octets restent introuvables, le programme continue et le loader signale l'échec.

L'option *Sans fenêtre* sous la fenêtre du patch en fait un vrai loader : le script s'exécute tout de suite, tous les arguments vont au programme.
Windows : programmes 32 et 64 bits. Linux : programmes ELF, avec le droit d'utiliser `ptrace` (refusé si `kernel.yama.ptrace_scope` vaut 2 ou 3).

## Icône

Le cadre *Icône* du panneau *Sortie* accepte .ico, .png, .svg... Sous Windows elle vaut pour le fichier et la fenêtre, sous Linux pour la fenêtre seulement.

## Protéger un patch

Dans **Sortie**, cochez **Protéger le patch (Ed25519)** avant de créer le patch avec F9. La case est décochée au premier lancement.
Le studio mémorise ce choix indépendamment de la compression et du projet `.rustine`. Les patchs déjà créés restent inchangés.

Le studio génère une clé par exécutable. Seule la clé publique est intégrée au modèle. Après l'ajout de l'icône, la compression éventuelle et l'ajout du projet,
le studio signe l'ensemble et efface la clé privée de la mémoire. Toute modification ultérieure du fichier invalide la signature.
Le patch vérifie les octets avant de lire le projet ou de demander les droits d'administration. En cas d'échec, il refuse l'application comme la restauration et renvoie le code 1.

**Pour distribuer le patch**, sélectionnez le fichier créé dans **Vérifications** et copiez son empreinte SHA-256 avec **Ctrl+C** ou le menu contextuel.
Publiez cette empreinte sur un canal de confiance. Avant de lancer le fichier, le destinataire peut la comparer au résultat de `sha256sum patch` sous Linux
ou de `Get-FileHash .\patch.exe -Algorithm SHA256` dans PowerShell. Chaque nouvelle création a sa propre empreinte.

Cette comparaison externe permet de détecter le remplacement complet du programme, son vérificateur compris. La signature intégrée ne certifie pas l'identité de l'éditeur et ne chiffre pas le contenu.

## Ligne de commande

Patch : `/silent`, `/restore`, `/overwrite`, `/startupworkdir <dossier>`, `/setvar <valeur>`, `/mute`, `/simulate`, `/log <fichier>`, et `/console` sous Linux
(aussi avec `--`). Code de sortie 0 si tout a réussi.

`/log` écrit le journal dans un fichier à la fin, en remplaçant le fichier s'il existe. Dans la fenêtre, l'onglet *Journal* propose *Copier* et *Enregistrer*.
Le texte commence par le nom du patch, la date, le système et la version de Rustine. Il contient les chemins des fichiers, donc souvent le nom de
l'utilisateur : à relire avant de le publier. Un patch en mode loader ignore `/log`.

Créateur : `rustine --build-linux patch --build-windows patch.exe projet.rustine`

En ligne de commande, ajoutez `--protect` pour activer la protection. Le créateur écrit les empreintes des fichiers signés sur la sortie standard.

```sh
rustine --protect --build-linux patch --build-windows patch.exe projet.rustine > SHA256SUMS
sha256sum --check SHA256SUMS
```

## Publier une version

Le numéro est dans `Cargo.toml` (`[workspace.package]`). Après le commit, pousser le tag du même numéro, par exemple `v0.1.0` :
GitHub Actions compile, teste sous Linux et Windows, puis publie les fichiers. En local, `packaging/appimage.sh` et `packaging/windows.sh` font les mêmes dans `dist/`.

## Organisation

- `crates/rustine-core` : moteur, modèle, restauration, simulation, format des patchs
- `crates/rustine-render` : la fenêtre du patch, dessinée par logiciel, commune aux patchs et au studio
- `crates/rustine-music` : lecteur XM, MOD et S3M
- `crates/rustine-stub` : le patch (X11 ou Win32)
- `crates/rustine` : le moteur du studio et sa ligne de commande
- `studio` : la fenêtre du studio (C++, Qt 6), qui appelle ce moteur par `studio/src/bridge.h`

Licence GPL v3. Voir [THIRD-PARTY.md](THIRD-PARTY.md) pour les autres parties.
