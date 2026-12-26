# Audit de Fennec v0.11.1 : IDE ultra léger, et IDE par défaut d'Unreal Engine (2026-12-26)

Deux questions :

1. Fennec tient-il la promesse d'un IDE **ultra léger** pour Unreal ?
2. Que manque-t-il pour le choisir dans **Editor Preferences > Source Code** et ne plus ouvrir Rider ?

Méthode : lecture du code de Fennec et des sources du moteur `Powerz_UE5.7` (5.7.4), exécution des tests, mesure de l'index sur Powerz, balayage en lecture seule des fichiers de Powerz. **Pas fait** : lancer l'application, lancer l'éditeur Unreal, compiler un plugin. Les points *(déduit)* viennent de la lecture du code et n'ont pas été reproduits.

## Décision (2026-12-26)

Étapes 1, 2 et 4 acceptées, **étape 3 refusée** : Fennec reste en lecture seule, le code est écrit par un agent IA, souvent externe. La complétion disparaît avec elle. Suivi dans `.scratch/unreal-ide/`.

**Correction** : un plugin placé dans `Engine/Plugins/Developer` casse la compilation de tous les projets C++ d'un moteur installé (vérifié). Il va dans `Engine/Plugins/Marketplace` (ADR-0013).

## Verdict

- **Ultra léger : oui.** 103,6 Mo avec Powerz ouvert et indexé, et la lenteur de réouverture de Powerz est réglée.
- **IDE par défaut : pas encore, pour deux raisons.** Unreal ne connaît pas Fennec (il faut un plugin, petit), et Fennec n'édite pas le code (c'est le vrai chantier).
- **L'édition contredit un principe écrit du projet** (« Not a code editor », README ; specs des phases 2 à 4). C'est une décision à prendre avant de coder, pas un oubli.

## 1. Légèreté et santé du code

| Mesure | Valeur | Source |
| --- | --- | --- |
| RAM au repos, sans projet | 65,6 Mo | CI, v0.11.1 |
| RAM au repos, Powerz indexé | 103,6 Mo | `docs/performance.md`, v0.10, portable |
| Démarrage | 258–276 ms (poste), 543 ms (CI) | docs, CI |
| Exécutable / installeur | 19,4 Mo / 4,2 Mo | release v0.11.1 |
| Index complet de Powerz (9 176 fichiers) | **6,3 s** (47 s documentées) | mesuré aujourd'hui |
| Réouverture de Powerz, index à jour | **206 ms** (38 s documentées) | mesuré aujourd'hui |

Les deux mesures d'index viennent d'un seul passage de l'exemple `index_project`, compilé sans LTO, avec un cache disque dans un état non contrôlé. L'ordre de grandeur est sûr, pas la décimale.

| Contrôle | Résultat |
| --- | --- |
| Tests Rust | tous verts |
| Tests frontend | 516 sur 516 |
| `clippy -D warnings`, `cargo fmt --check`, `svelte-check` | propres |
| `npm audit` | 0 vulnérabilité |

Le découpage (crates isolées, modules chargés à la demande, débogueur et IA dans des processus séparés) permet d'ajouter l'édition sans coût au repos.

À corriger dans la documentation : `docs/performance.md` annonce toujours 38 s de réouverture, et le README un binaire de 6,2 Mo (v0.1).

## 2. Ce qui bloque l'intégration à Unreal

### B1. Unreal ne connaît pas Fennec — Bloquant, petit

La liste **Source Code Editor** contient les plugins qui implémentent `ISourceCodeAccessor`. Il n'existe ni réglage « commande personnalisée » ni autre point d'entrée. L'accessor de VS Code (`Engine/Plugins/Developer/VisualStudioCodeSourceCodeAccess`) est un bon modèle : une classe et un module qui lancent un exécutable avec des arguments.

### B2. Le visualiseur est en lecture seule — Bloquant, gros

`app/src/lib/codemirror.ts:279-280` : `readOnly.of(true)`, `editable.of(false)`. Aucune commande backend n'écrit de fichier. Double-cliquer une classe dans Unreal montrerait donc le code sans permettre de le modifier.

### B3. Perforce : 9 579 fichiers de Powerz sur 9 580 sont en lecture seule — Bloquant pour B2

L'édition n'a pas de sens sur Powerz sans `p4 edit` à la première frappe ou à l'enregistrement. Aucune intégration Perforce n'existe.

### B4. Ouvrir un fichier du moteur crée une fenêtre parasite — Haute

`AActor` se trouve hors de la racine du projet. `window_for_file` (`cli.rs`) ne trouve donc aucune fenêtre, et `find_project_dir` ne trouve aucun projet au-dessus : vérifié pour `Actor.h`, `Array.h` et `AbilitySystemComponent.h`. Fennec ouvre alors une **nouvelle fenêtre** en mode dossier simple sur `Classes/GameFramework`, sans index ni projet. Chaque dossier moteur différent en ouvre une autre.

→ Ajouter `--project <uproject>` à la ligne de commande : la fenêtre de ce projet affiche le fichier, où qu'il soit.

### B5. Le code affiché peut être périmé — Haute

`FileViewer.svelte:66-79` ne relit pas un onglet déjà affiché : un saut dans le même fichier déplace seulement le curseur. L'événement `filesChanged` ne met à jour que l'arborescence (`files.svelte.ts:156`). Après une modification par Claude Code, un sync Perforce ou « New C++ Class », l'onglet actif montre l'ancien texte et la ligne visée peut être fausse.

**À corriger même sans intégration Unreal** : c'est l'usage actuel, avec un agent à côté.

### B6. La ligne de commande ne couvre pas ce qu'Unreal envoie — Moyenne

- **Plusieurs fichiers** : `OpenSourceFiles` en envoie une liste, `parse_args` ne garde que le premier.
- **Colonne 0** : Unreal passe souvent `0`. `a.cpp:120:0` n'est pas reconnu et devient un nom de fichier. Le plugin doit utiliser `--line`, ou Fennec accepter `0`.
- **Plusieurs `.uproject` dans le dossier** : le fichier demandé est perdu après le choix (limite déjà notée, phase 4, ticket 03). `--project` la supprime.

### B7. Ouvertures rapprochées au démarrage — Moyenne *(déduit)*

- `App.svelte` écoute `open-at` seulement **après** l'ouverture du projet : une demande reçue entre-temps est perdue ou ouvre une seconde fenêtre.
- `tauri-plugin-single-instance` 2.4.5 laisse démarrer un second Fennec complet si la fenêtre de la première instance n'existe pas encore. La 2.5.5 attend jusqu'à une seconde.

### B8. Visual Studio reste nécessaire — À savoir

Sous Windows, `CanCompileSourceCode()` exige l'accessor Visual Studio 2022 ou 2026 **quel que soit l'IDE choisi** ; sinon Unreal refuse d'ouvrir les fichiers. Fennec remplace donc Rider, pas l'installation de Visual Studio. Ce poste a VS Community 2022.

## 3. Ce qui manque pour quitter Rider au quotidien

| Manque | État actuel | Priorité |
| --- | --- | --- |
| Édition, enregistrement, annulation | absent | 1 |
| Checkout Perforce | absent | 1 |
| Conserver BOM et CRLF | BOM retiré à la lecture ; Powerz : 602 fichiers avec BOM, 9 517 en CRLF, 63 en LF | 1 |
| Refuser d'éditer les fichiers non UTF-8 ou tronqués | décodage avec perte ; 2 fichiers non UTF-8 dans Powerz | 1 |
| Conflit avec une modification externe | absent (voir B5) | 1 |
| Complétion depuis l'index, macros `UPROPERTY` / `UFUNCTION` | absent | 2 |
| Rechercher les usages | absent, écarté par l'ADR-0005 | 2 |
| Coloration `.usf`, `.ush`, `.ini` | texte brut | 3 |
| Renommage, erreurs en direct | absents | clangd en option, plus tard |

Ne pas intégrer clangd par défaut : l'ADR-0005 lui attribue des gigaoctets de RAM sur un projet Unreal, ce qui détruirait la promesse de légèreté. L'index tree-sitter suffit pour une complétion approximative par nom.

Reste aussi ouvert le ticket 10 du débogueur : pas à pas, variables locales et arrêt sur `ensure` n'ont pas été validés sur le vrai éditeur Powerz.

## 4. Conception proposée du plugin

`FennecSourceCodeAccess`, module `UncookedOnly`, Win64, sources dans `integrations/unreal/`.

| Appel d'Unreal | Action |
| --- | --- |
| `CanAccessSourceCode` | `fennec.exe` trouvé par `InstallLocation`, dans `HKCU\...\Uninstall\Fennec` |
| `OpenSolution`, `OpenSolutionAtPath` | `fennec.exe "<uproject>"` |
| `DoesSolutionExist` | le `.uproject` existe (pas besoin de `.sln`) |
| `OpenFileAtLine` | `fennec.exe --project "<uproject>" "<fichier>" --line N --column M`, valeurs ramenées à 1 minimum |
| `OpenSourceFiles` | la même commande avec plusieurs fichiers |
| `AddSourceFiles` | `true` : le watcher suit déjà les nouveaux fichiers |
| `SaveAllOpenDocuments` | `true` ; à relier à Fennec quand l'édition existera |

Points d'attention :

- **Binaire lié au moteur.** Une DLL ne sert que pour un build précis (`BuildId` 47537391 ici). Fennec doit livrer les sources et compiler le plugin pour le moteur du projet.
- **Emplacement.** Dans le moteur : aucun impact sur le dépôt, à refaire à chaque nouveau moteur. Dans `Powerz/Plugins` : partagé avec l'équipe par Perforce. **Recommandé : dans le moteur, dossier `Engine/Plugins/Marketplace`** (voir la correction en tête), tant que tu es le seul utilisateur.
- **Choix par défaut.** `PreferredAccessor=Fennec`, section `[/Script/SourceCodeAccess.SourceCodeAccessSettings]` de `%LOCALAPPDATA%\UnrealEngine\5.7\Saved\Config\WindowsEditor\EditorSettings.ini` (aujourd'hui `Rider`). À écrire éditeur fermé, avec sauvegarde de l'ancienne valeur pour pouvoir revenir en arrière.
- **Dans Fennec** : un bouton « Utiliser Fennec comme IDE d'Unreal » dans les réglages du module Unreal, qui compile, installe et règle la préférence, plus l'action inverse.

## 5. Plan

| Étape | Contenu | Taille | Résultat |
| --- | --- | --- | --- |
| **1. Fiabiliser l'ouverture** | B4, B5, B6, B7 | S | Utile dès aujourd'hui, sans plugin |
| **2. Plugin Unreal** | B1, bouton d'installation | S–M | Fennec sélectionnable ; double-clic vers le bon fichier et la bonne ligne |
| **3. Édition minimale** | ADR qui change le principe ; B2, B3, encodages, conflits, `SaveAllOpenDocuments` | L | Fennec utilisable comme IDE par défaut |
| **4. Confort** | complétion, usages, coloration shaders et ini | M–L | Rider devient inutile pour l'essentiel |

Garde-fou pour chaque étape : RAM au repos avec Powerz sous 150 Mo (103,6 Mo aujourd'hui ; la cible officielle est 250 Mo, trop large pour « ultra léger »).

Les étapes 1 et 2 ne touchent pas au principe de lecture seule. Après elles, Fennec peut déjà être l'IDE par défaut en **lecture**, avec « Open in external editor » pour écrire.

## Décision à prendre

**Fennec devient-il un éditeur ?**

- **Oui, minimal (recommandé)** : édition, enregistrement, Perforce, sans refactoring ni clangd. C'est nécessaire pour remplacer Rider.
- **Non** : s'arrêter à l'étape 2. Fennec reste le point d'entrée d'Unreal et l'écriture se fait dans l'agent ou un éditeur externe.
