# Massif pour Minecraft

Le mod relie votre monde Minecraft à [Massif](../README.md), l'éditeur de cartes. Appuyez sur **G** en jeu : Massif s'ouvre sur le terrain autour de vous, et ce que vous y modifiez (relief, terrains, biomes, structures, eau) apparaît dans le jeu environ une demi-seconde après chaque coup de pinceau. Rien à exporter.

**Minecraft Java 26.1 à 26.4**, avec **Fabric** (+ Fabric API), **NeoForge** ou **Forge**. Solo et multijoueur.

## Fonctionnalités

- **Direct** : chaque changement de Massif est écrit dans le monde et encadré de votre couleur.
- **Aperçu** : vous seul voyez les changements, jusqu'à **Valider** ou **Rejeter**.
- **Annuler / Rétablir** : le jeu et Massif partagent le même historique.
- **Zone ici / Monde entier** : importe les 33 × 33 chunks autour de vous, ou jusqu'à 16 384 chunks enregistrés.
- **Synchro monde** : ce qui change en jeu (blocs posés ou cassés, explosions, autres joueurs) arrive dans Massif.
- **Synchro météo** : les vues 3D de Massif suivent l'heure et la météo du monde.
- **Collaboration** : plusieurs Massif dessinent le même terrain.
- **Joueurs et caméra** : les joueurs apparaissent dans Massif avec leur skin ; en jeu, un œil montre où chacun regarde dans Massif.
- **Téléportation** : clic droit sur la carte 2D de Massif ▸ *Teleport here in the game* (créatif, spectateur ou admin).
- **Administration** (serveur) : choix de qui peut se lier, journal des constructions avec annulation par joueur.

Seul ce que Massif a modifié est écrit : les blocs que vous posez en jeu restent, sauf si Massif change le même bloc.

## Installation

Il faut **le mod** et **l'application Massif**, à construire tous les deux depuis la même branche de ce dépôt.

1. Construisez l'application (Rust, version fixée par `rust-toolchain.toml`) :
   ```bash
   cargo build --release -p massif-app
   ```
2. Construisez le mod (JDK 25) :
   ```bash
   cd mod
   ./gradlew build      # Windows : .\gradlew.bat build
   ```
   Les jars sont dans `mod/versions/<version>-<loader>/build/libs`.
3. Copiez le jar de votre version et de votre loader dans le dossier `mods` (avec Fabric API sur Fabric). Sur un serveur, installez-le **sur le serveur et chez chaque joueur**.

## Première utilisation

1. Ouvrez un monde et appuyez sur **G**.
2. La première fois, cliquez **▼** à côté de **Lancer Massif**, indiquez le chemin de `massif.exe` (`target/release/massif.exe` ; `Massif.app` sur Mac), puis **Enregistrer**. La variable d'environnement `MASSIF_EXE` fait la même chose.
3. Choisissez **Zone ici**. Massif s'ouvre : gardez les deux fenêtres côte à côte.
4. Sculptez ou peignez dans Massif, le monde suit. **G** ou **Retour au jeu** ferme le menu, le lien reste actif.

Astuce : en cas d'hésitation, passez en **Mode : aperçu** avant de dessiner.

## Touches

| Touche | Action |
|---|---|
| **G** | ouvre le menu Massif |
| non assignée | importer la zone |
| non assignée | importer le monde entier |

Modifiables dans Options ▸ Contrôles ▸ Massif.

## Commandes

| Commande | Effet |
|---|---|
| `/massif` | ouvre le menu |
| `/massif mode live` · `preview` | mode direct ou aperçu |
| `/massif apply` · `discard` | valide ou rejette l'aperçu |
| `/massif undo` · `redo` | annule ou rétablit vos changements |
| `/massif area` · `whole` | importe les environs ou le monde entier |
| `/massif sync on\|off` | synchro monde |
| `/massif events on\|off` | synchro météo |
| `/massif collab on\|off` | collaboration |
| `/massif launch` | ouvre Massif |
| `/massif rejoin` | recharge le monde pour prendre la nouvelle hauteur |
| `/massif color 4fa3ff` | change votre couleur |
| `/massif option open on\|off` | ouvrir Massif avec le menu |
| `/massif option import on\|off` | importer à chaque ouverture |
| `/massif path <chemin>` | indique où est Massif |
| `/massif invite` | affiche le lien d'invitation, si Massif héberge la carte (Fichier ▸ Travailler ensemble) |

### Admins

Les opérateurs (niveau 2 et plus) et l'hôte d'un monde solo ou LAN.

| Commande | Effet |
|---|---|
| `/massif admin` | écran d'administration (journal, joueurs) |
| `/massif admin allow` · `deny` · `default <joueur>` | qui peut se lier |
| `/massif admin viewer <joueur>` | autorise à regarder seulement |
| `/massif admin newcomers allow` · `deny` | règle pour les joueurs non décidés |
| `/massif invite <joueur>` (`editor` ou `viewer`) | autorise un joueur et l'invite dans son chat |

## Limites

- Les coffres, panneaux et autres blocs à données arrivent vides.
- En aperçu, les biomes n'apparaissent qu'après **Valider**.
- L'eau n'est pas stabilisée comme à l'export : exportez la carte depuis Massif pour cela.

Détails techniques : [Live in Minecraft](../docs/minecraft-link.md).
