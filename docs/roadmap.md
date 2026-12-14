# Feuille de route

La feuille de route suit des tranches verticales, de PostgreSQL jusqu'à l'API
ou à l'interface. Le [catalogue](features.md) précise les fonctions disponibles
et leurs limites.

## État actuel

Sur `reboot/mvp-foundation` à la révision `22abf93`, les phases 0 à 3 sont terminées côté API.
Les lectures de patrimoine (4.1), les flux et leurs sources (4.2) sont
disponibles. Le jeu de démonstration de 4.3 est prêt. **La validation en
usage réel reste ouverte.**

- **Conception** — un parcours défini ou un contrat proposé décrit la cible.
- **✅ Étape terminée** — pour une implémentation, le code est intégré dans le périmètre indiqué.
  Les [routes HTTP](api.md) et les commandes serveur sont distinctes.
- **Validation en usage réel** — elle demande un parcours complet et un usage
  régulier selon les [critères de réussite](product-foundation.md#critères-de-réussite).
- **Livraison** — aucune livraison du MVP complet n'est attestée ici.
  La disponibilité d'une route ne suffit pas à déclarer un écran Web livré.

## Phase 0 — Recentrage ✅

### 0.1 — Fondation produit ✅

- définir la vision, l'utilisateur initial et le périmètre du MVP ;
- documenter les parcours principaux et les critères de réussite ;
- conserver la version `0.1.0` comme référence historique.

### 0.2 — Fondation technique ✅

- retenir Rust, Axum, SQLx et PostgreSQL sans ORM ;
- adopter un monolithe modulaire organisé par fonctionnalité ;
- documenter les décisions structurantes dans des ADR ;
- préparer l'environnement PostgreSQL de développement et d'intégration ;
- définir les vérifications locales et la stratégie de tests.

**Résultat :** le projet dispose d'un périmètre clair et d'un socle technique
simple sur lequel reconstruire le MVP.

## Phase 1 — Comptes et patrimoine initial ✅

La première photographie reposait sur le dernier rapprochement de chaque
compte. Depuis l'étape 2.5, le résumé tient compte des mouvements postérieurs.

### 1.1 — Foyer et établissements ✅

- Créer, lister et consulter les foyers financiers.
- Consulter le catalogue global en lecture seule avec `GET /v1/institutions`.

À l'origine, chaque foyer gérait ses établissements. L'[ADR-0008](adr/0008-global-financial-institution-catalog.md)
a remplacé ces routes par un catalogue commun, administré côté serveur.

### 1.2 — Comptes ✅

Les [comptes](api.md#comptes) d'actif et de dette utilisent la devise du foyer.
Le rattachement à un établissement est facultatif. L'API permet de créer,
consulter et modifier un compte, de l'archiver à solde nul et de le restaurer.

### 1.3 — Soldes de rapprochement ✅

Le compte et son solde initial sont créés atomiquement. L'API permet d'ajouter
et de corriger les [rapprochements datés](api.md#soldes-de-rapprochement)
d'un compte actif en conservant leur source. Leur historique reste consultable
du plus récent au plus ancien, même après archivage.

### 1.4 — Première vue consolidée ✅

- utiliser le dernier solde connu de chaque compte actif ;
- distinguer les actifs et les dettes ;
- calculer le patrimoine net ;
- exposer le résultat par l'API du foyer ;
- couvrir le parcours complet par un test d'intégration PostgreSQL.

**Résultat :** l'utilisateur peut représenter la photographie actuelle de son
patrimoine et obtenir un total consolidé par l'API.

## Phase 2 — Transactions manuelles ✅

### 2.1 — Conception et stockage ✅

- définir les transactions signées et leurs invariants dans un ADR ;
- rattacher les catégories au foyer ;
- modéliser les transactions ordinaires et les transferts ;
- créer le schéma PostgreSQL et ses contraintes ;
- introduire les identifiants et types métier nécessaires.

### 2.2 — Catégories ✅

- créer automatiquement le catalogue initial de chaque foyer ;
- créer et lister les catégories actives ;
- filtrer les catégories par nature ;
- renommer et archiver une catégorie ;
- préserver les catégories archivées sur l'historique existant.

### 2.3 — Transactions ordinaires ✅

- créer une transaction manuelle de revenu ou de dépense ;
- consulter une transaction et lister celles du foyer ;
- filtrer et paginer la liste ;
- modifier les champs autorisés ;
- supprimer logiquement une transaction ;
- valider le compte, la catégorie et la date de comptabilisation ;
- protéger les mouvements de transfert et les champs bancaires importés ;
- couvrir les règles par des tests unitaires et un test d'intégration PostgreSQL.

### 2.4 — Transferts atomiques ✅

- créer un transfert et ses deux mouvements dans une transaction PostgreSQL ;
- calculer le signe de chaque mouvement selon le rôle du compte ;
- consulter et lister les transferts ;
- modifier atomiquement le transfert et ses deux mouvements ;
- supprimer logiquement le transfert et ses deux mouvements ;
- tester les transferts entre comptes actifs et comptes de dette.

### 2.5 — Soldes calculés ✅

- partir du dernier solde de rapprochement de chaque compte ;
- ajouter les transactions non supprimées strictement postérieures ;
- exposer le solde calculé de chaque compte ;
- recalculer les actifs, les dettes et le patrimoine net.

### 2.6 — Flux mensuels ✅

Le rapport calcule les revenus et dépenses selon la nature et l'effet
économique des opérations, hors transferts. Il regroupe les flux par catégorie,
y compris « Non catégorisé », et permet de retrouver les sources de chaque total.

La [collection consolidée](client-contracts.md#collection-consolidée-des-opérations)
compte chaque transfert une seule fois. La pagination fournit le total exact
des opérations correspondant aux filtres.

## Phase 3 — Import CSV ✅

### 3.1 — Configuration et prévisualisation ✅

La [prévisualisation](api.md#prévisualisation-dun-relevé-csv) analyse le texte
et son format pour un compte actif. Elle renvoie les lignes valides et rejetées
sans enregistrer le relevé ni modifier les soldes.

### 3.2 — Import et déduplication ✅

La [confirmation](api.md#confirmation-dun-relevé-csv) revalide le relevé et la
sélection, importe les lignes atomiquement et conserve leur provenance.
La déduplication protège le réimport des mêmes lignes du même texte sur le
même compte. Les transactions importées peuvent ensuite être catégorisées.

## Phase 4 — Tableau de bord du MVP

### 4.1 — Patrimoine ✅ côté API

- Le [résumé](api.md#patrimoine) et les [comptes](api.md#comptes) donnent
  le patrimoine actuel et les soldes qui le composent.
- La [répartition par établissement](client-contracts.md#patrimoine-par-établissement)
  regroupe les comptes actifs et permet de retrouver les totaux du résumé.
- L'[historique](api.md#patrimoine-historique) reconstruit les fins de journée
  ou de mois selon l'[ADR-0010](adr/0010-historical-net-worth.md). Les points
  incomplets restent identifiables.

### 4.2 — Revenus et dépenses ✅ côté API

Les [flux mensuels](api.md#flux-mensuels) donnent les revenus, les dépenses,
le flux net et la ventilation par catégorie. Les filtres de la collection des
transactions permettent de retrouver les sources, y compris sans catégorie.

### 4.3 — Démonstration disponible, usage réel à valider

Le [jeu synthétique](demo-data.md) se charge et se réinitialise par commande
d'administration. Le [scénario d'octobre](../tests/demo_dataset/october.rs)
compare les flux à leurs sources, les comptes aux établissements et le résumé
à l'historique avant import, après confirmation et après réimport.

Pour statuer sur le MVP, il reste à vérifier le parcours du foyer au tableau
de bord et au rapport mensuel, puis à confronter les totaux aux relevés en
usage régulier avec des données personnelles. Le propriétaire pourra alors
décider si les critères de réussite sont atteints ou quelles difficultés
corriger en priorité.

## Comparaison avec le client Web

La [feuille de route Web](https://github.com/MistyDream/beehive_vault_web/blob/9e02d8f9d0b6ce7c69d2407a81d7f4c000d0013b/docs/roadmap.md)
et le [catalogue Web](https://github.com/MistyDream/beehive_vault_web/blob/9e02d8f9d0b6ce7c69d2407a81d7f4c000d0013b/docs/features.md)
à la révision `9e02d8f` donnent les indications suivantes. Les numéros
d'étape de chaque dépôt sont indépendants.

| Parcours | État indiqué côté Web et écarts à vérifier dans [Web #24](https://github.com/MistyDream/beehive_vault_web/issues/24) |
|---|---|
| Foyer et comptes | Foyer actif, comptes et ajout de soldes disponibles. La correction est indiquée comme implémentée en 5.1, encore à valider avec l'API réelle. |
| Référentiels | L'étape 5.2 reste à faire selon son titre, alors que le texte et le catalogue annoncent les catégories et les établissements disponibles. Le catalogue classe aussi les établissements parmi les fonctions prévues. |
| Patrimoine et mois courant | La vue d'ensemble est annoncée disponible. Le regroupement par rôle ne démontre ni l'affichage par établissement ni celui de l'évolution du patrimoine. Vérifier ces deux vues séparément. |
| Transactions, transferts et CSV | Le catalogue décrit des parcours conçus. La phase 6 reste à faire et la feuille de route ne situe pas l'import CSV. Vérifier l'aperçu et la confirmation séparément. |
| Rapport mensuel et sources | Le catalogue les classe comme conçus et la phase 7 reste à faire. La synthèse du mois courant ne couvre pas le choix d'un mois et la consultation des sources. |
| Validation | La phase 8 prévoit encore des données représentatives. Le jeu API existe déjà. Les essais navigateur et l'usage régulier restent à documenter. |
| Accès à l'API | Le proxy Nuxt figure en phase 2 terminée et parmi les fonctions prévues. Distinguer aussi le contrat Problem Details disponible de son traitement dans chaque parcours. |
| Authentification | Le catalogue Web décrit un MVP sans authentification et reporte le partage familial. Distinguer l'état actuel des décisions de conception de l'ADR-0011. |

[API #18](https://github.com/MistyDream/beehive_vault_api/issues/18) couvre
la mise à jour documentaire de ce dépôt. Son volet se termine à l'intégration
de sa PR. Le bilan commun attend l'intégration des deux PR documentaires.

## Authentification et accès aux foyers — conception

L'[ADR-0011](adr/0011-household-access.md) consigne les décisions du propriétaire
et la [proposition API-15](client-contracts.md#authentification-et-accès-aux-foyers).
Les comptes locaux et les rattachements à droits égaux sont retenus pour le
MVP. Le mécanisme de session reste proposé. Sa mise en œuvre et sa mise en
service avec le client Web restent à planifier. L'API locale retourne encore
tous les foyers sans authentification.

## Après validation du MVP

L'ordre sera déterminé par l'usage réel plutôt que par la quantité de fonctions
possibles. Les candidats principaux sont :

- budgets et opérations récurrentes ;
- objectifs d'épargne et projections ;
- suivi détaillé des investissements ;
- synchronisation bancaire ;
- partage familial avancé, invitations et rôles ;
- suivi immobilier et des crédits ;
- analyses financières avancées.
