# Catalogue des fonctionnalités

Ce catalogue décrit le périmètre intégré côté API. La [feuille de route](roadmap.md)
conserve les étapes de réalisation et [compare les statuts Web](roadmap.md#comparaison-avec-le-client-web).

## Statuts

- **Disponible** — implémenté dans une [route HTTP](api.md) ou une commande
  d'administration, selon la section.
- **Proposé** — contrat de conception sans implémentation disponible.
- **À valider** — le parcours complet demande encore une vérification en usage réel.
- **Différé** — idée à réévaluer après le MVP.

La disponibilité côté serveur ne prouve ni la réalisation d'un écran Web,
ni la validation en usage réel, ni la livraison du MVP.

## Routes HTTP disponibles

| Domaine | Fonctionnalité | Limites actuelles |
|---|---|---|
| Technique | `GET /healthz` pour le processus et `GET /readyz` pour PostgreSQL | Sondes hors du préfixe `/v1` |
| Technique | Erreurs HTTP Problem Details RFC 9457 | Textes humains en anglais, sans identifiant d'occurrence |
| Foyer | Création, liste et consultation individuelle des [foyers financiers](api.md#foyers) | Tous les foyers de l'installation locale sont visibles sans authentification ni autorisation |
| Établissements | `GET /v1/institutions` consulte le [catalogue global](api.md#établissements) | Lecture seule, rattachement facultatif d'un compte |
| Comptes | Création, consultation, collections actives ou archivées et modification | Devise identique à celle du foyer |
| Comptes | Gestion des comptes d'actif et de dette | Pas de positions détaillées pour les investissements |
| Comptes | Sous-totaux par rôle, archivage à solde nul et restauration | Les comptes archivés restent principalement en lecture seule |
| Soldes | Solde initial, rapprochements datés, corrections et historique accessible après archivage | Dates non futures dans le fuseau du foyer, nouveaux rapprochements strictement chronologiques |
| Soldes | Solde courant calculé | Ajoute les transactions non supprimées strictement postérieures au rapprochement |
| Catégories | Catalogue initial propre à chaque foyer | Pas de sous-catégories |
| Catégories | Création, filtrage, renommage et archivage | Une catégorie possède une nature immuable |
| Transactions | Création manuelle d'un revenu ou d'une dépense | Montant nominal positif et effet `standard` ou `reversal` |
| Transactions | Collection consolidée, filtres et pagination exacte | Un transfert compte comme une seule opération ; page 1 et limite 50 par défaut |
| Transactions | Résumés incorporés et montants dérivés | Compte et catégorie archivés conservés dans l'historique |
| Transactions | Modification et suppression logique | Les mouvements de transfert sont protégés des modifications isolées |
| Transferts | Création et consultation des deux mouvements liés | Les montants signés sont calculés selon les types de comptes |
| Transferts | Modification et suppression atomiques | Les deux mouvements sont toujours traités ensemble |

### Import CSV

Les deux requêtes ciblent un compte actif sous
`/v1/households/{household_id}/accounts/{account_id}/imports/csv`.
Le texte CSV est limité à 1 Mio et 5 000 enregistrements de données.

- [Prévisualisation](api.md#prévisualisation-dun-relevé-csv) · `POST /preview`
  analyse `csv` et `format` sans écriture. Chaque élément de `rows` indique
  sa ligne et son statut `valid` ou `rejected`. Le montant signé ne suffit
  pas à déterminer la nature et l'effet.
- [Confirmation](api.md#confirmation-dun-relevé-csv) · `POST /confirm`
  reçoit de nouveau `csv` et `format`, avec `fileName` et la sélection `rows`
  (`line`, `nature`, `effect`). Après revalidation, l'import est atomique,
  sans catégorie, avec conservation de la provenance. Chaque résultat donne
  le statut `imported` ou `duplicate` et l'identifiant `transactionId`.
  La déduplication associe compte, empreinte du texte exact et première ligne
  physique de l'enregistrement. Deux relevés différents peuvent se recouper.

### Patrimoine et flux mensuels

Les chemins ci-dessous sont relatifs à `/v1/households/{household_id}`.

| Lecture | Résultat et limites |
|---|---|
| [Résumé actuel](api.md#patrimoine) · `GET /summary` | `assets`, `liabilities`, `netWorth` et `currency` à partir des soldes calculés des comptes actifs. |
| [Répartition par établissement](client-contracts.md#patrimoine-par-établissement) · `GET /net-worth/by-institution` | Chaque groupe de `groups` contient ses totaux et ses comptes actifs dans `accounts`. Les comptes sans établissement forment le dernier groupe (`institutionId` à `null`). À données identiques, la somme des groupes correspond au résumé. |
| [Historique du foyer](api.md#patrimoine-historique) · `GET /net-worth/history` | `dateFrom`, `dateTo` et `granularity` obligatoires, jusqu'à 366 jours (`day`) ou 120 mois (`month`). Si un compte, même archivé, n'a encore aucun rapprochement à la date du point, `missingAccountCount` est positif, les trois totaux du point valent `null` et la série indique `complete: false`. |
| [Rapport mensuel](api.md#flux-mensuels) · `GET /monthly-flows/{month}` | Revenus, dépenses, flux net et ventilation par catégorie sur un mois civil `YYYY-MM`. Les transferts et les transactions supprimées sont exclus. |
| [Sources du rapport](api.md#transactions) · `GET /transactions` | Reprendre les bornes du mois et la nature, puis filtrer si besoin par `categoryId` ou `uncategorized=true`. La liste est paginée. |

## Administration disponible hors HTTP

Le binaire [`beehive_vault_admin`](../src/bin/beehive_vault_admin.rs) fournit
deux familles de commandes.

- [Établissements](development.md#administrer-le-catalogue-détablissements) —
  `institutions list`, `institutions add`, `institutions rename` et
  `institutions import` gèrent le catalogue global. L'import est explicite et additif.
- [Jeu de démonstration](demo-data.md) — sur une base isolée, `demo load` charge
  le foyer synthétique ou préserve le foyer déjà chargé. `demo reset` supprime
  ce foyer avec ses modifications et imports. Le [relevé fourni](../demo/statement.csv)
  reste à importer par les deux routes CSV.

## Vérifications et validation du MVP

Les [vérifications locales](development.md#vérifications-locales) couvrent entre
autres l'[analyse CSV](../src/features/csv_import/domain.rs), les [limites des corps HTTP](../tests/csv_import_preview/confirmation.rs),
les [groupes par établissement](../src/features/net_worth/domain.rs) et les
[calculs historiques](../src/features/net_worth/history.rs).

Les scénarios suivants exigent une base PostgreSQL isolée. `cargo test --all-targets`
les ignore par défaut.

| Scénario | Contrôle prévu |
|---|---|
| [Prévisualisation](../tests/csv_import_preview.rs) | Comparer les transactions, rapprochements, soldes et résumé avant et après l'aperçu. |
| [Confirmation](../tests/csv_import_preview/confirmation.rs) | Vérifier la provenance, l'annulation en cas d'erreur et les confirmations concurrentes. |
| [Répartition](../tests/financial_foundation.rs) | Rapprocher les groupes du résumé en excluant les comptes archivés. |
| [Historique](../tests/financial_foundation/history.rs) | Vérifier les dates locales, les corrections, le transit des transferts et les comptes archivés. |
| [Flux mensuels](../tests/monthly_flows.rs) | Retrouver les transactions qui composent les totaux du mois. |
| [Démonstration](../tests/demo_dataset.rs) | Rejouer le chargement, l'import et la remise à zéro. En [octobre 2026](demo-data.md#du-flux-doctobre-à-la-variation-de-patrimoine), le patrimoine attendu passe de 1 045 à 1 080 EUR après confirmation et reste à 1 080 EUR après réimport. |

**À valider en usage réel** — l'étape 4.3 de la [feuille de route](roadmap.md)
reste ouverte jusqu'au bilan du parcours complet et de l'usage régulier.
Le jeu synthétique fournit des résultats de référence pour cette vérification.

## Contrat proposé

L'[authentification et l'accès aux foyers](client-contracts.md#authentification-et-accès-aux-foyers)
relèvent de la proposition API-15. Les sessions, le contrôle des rattachements
et l'administration des identités ne sont pas disponibles. L'[ADR-0011](adr/0011-household-access.md)
distingue les décisions du propriétaire des modalités techniques proposées.

## Idées après le MVP

Leur périmètre et leur priorité seront décidés après le bilan d'usage.

- budgets et alertes ;
- opérations planifiées ou récurrentes ;
- suivi des abonnements et de l'évolution de leur coût ;
- détection automatique des opérations récurrentes ;
- calendrier de trésorerie et solde prévisionnel ;
- règles de catégorisation automatique ;
- rapprochement bancaire et identification des écarts ;
- détection des doublons, frais nouveaux et dépenses inhabituelles ;
- objectifs d'épargne et projections ;
- enveloppes financières françaises comme le PEA, le CTO, l'assurance-vie, le
  PEL, le Livret A et le LDDS ;
- suivi détaillé des titres et investissements ;
- suivi consolidé des frais bancaires, de courtage et de gestion ;
- synchronisation bancaire ;
- partage familial avancé, invitations et rôles au-delà des droits égaux retenus pour le MVP ;
- remboursements et dépenses partagées ;
- pièces jointes et justificatifs associés aux transactions ;
- tags personnalisés pour compléter les catégories ;
- historique des modifications et restauration des données supprimées ;
- export complet et portabilité des données ;
- gestion multidevise et taux de change ;
- suivi immobilier et détaillé des crédits ;
- fiscalité ;
- analyses financières avancées.

## Synchronisation bancaire différée

Le MVP conserve l'ajout manuel des comptes et des transactions. L'import CSV
constitue la première automatisation disponible afin de valider la qualité des
données, la prévisualisation et la déduplication avant d'introduire une
intégration externe.

Une évolution ultérieure pourra s'appuyer sur un prestataire d'agrégation
bancaire pour récupérer, après consentement de l'utilisateur, les comptes, leurs
soldes et leurs transactions. Cette synchronisation complétera toujours l'ajout
manuel, nécessaire pour les espèces, les établissements non pris en charge et
certains comptes d'investissement ou de dette.

Cette évolution devra traiter explicitement :

- l'identité de l'utilisateur auprès du prestataire et le rattachement de chaque
  connexion à un foyer ;
- les identifiants externes et l'idempotence des synchronisations ;
- la distinction entre soldes bancaires, soldes de rapprochement et soldes
  calculés par Beehive Vault ;
- les transactions ajoutées, modifiées ou supprimées par la banque ;
- les erreurs de synchronisation, les webhooks et le renouvellement du
  consentement bancaire ;
- la conservation des secrets et appels au prestataire exclusivement côté
  serveur.

La connexion bancaire ne déplacera jamais d'argent. Elle restera une source de
données importées dont Beehive Vault maîtrise la normalisation et la traçabilité.
