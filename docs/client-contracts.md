# Contrats API du nouveau client Web

- Statut : disponible
- Date : 2026-12-12

Ce document décrit les contrats du nouveau client Web. La [vue d'ensemble de l'API](api.md) reste la référence du comportement disponible.

## Principes communs

- les montants sont transmis sous forme de chaînes décimales en base 10, sans notation exponentielle ;
- une chaîne monétaire accepte au maximum 16 chiffres avant le séparateur et 4 chiffres après celui-ci, conformément à `NUMERIC(20, 4)` ;
- les zéros décimaux finaux ne font pas partie du contrat : deux chaînes qui représentent la même valeur peuvent avoir une échelle différente ;
- les erreurs utilisent les Problem Details RFC 9457 déjà disponibles ;
- les réponses de lecture incorporent uniquement les résumés nécessaires à leur affichage immédiat ;
- les requêtes de mutation continuent de référencer les ressources par leur identifiant ;
- les membres JSON inconnus restent ignorés pour préserver la compatibilité ascendante.

## Pagination

Les collections paginées conservent les paramètres `page` et `limit` définis par l'[ADR-0006](adr/0006-page-based-pagination.md). L'enveloppe et son `total` exact suivent l'[ADR-0009](adr/0009-stabilize-web-client-contracts.md) :

```json
{
  "items": [],
  "page": 1,
  "limit": 50,
  "total": 127
}
```

`total` est un entier positif ou nul qui compte les éléments correspondant aux filtres avant pagination. Une page située après la dernière page retourne `items: []` tout en conservant le même total. Le client détermine l'existence d'une page suivante avec `page * limit < total` ; l'API ne duplique donc pas cette information dans un membre `hasMore`.

Cette enveloppe s'applique aux collections des transactions et des transferts. Dans la collection consolidée des transactions, un transfert compte comme une seule opération.

## Résumés incorporés

Une transaction ordinaire incorpore un résumé compact de son compte :

```json
{
  "id": "019c…",
  "name": "Compte courant",
  "kind": "checking",
  "archived": false
}
```

Sa catégorie facultative utilise un résumé compact distinct :

```json
{
  "id": "019c…",
  "name": "Alimentation",
  "kind": "expense",
  "archived": false
}
```

Ces résumés utilisent le nom actuel de la ressource. Ils restent produits lorsque le compte ou la catégorie est archivé, mais ne constituent pas un instantané historique de son ancien nom. Ils n'incluent ni dates techniques, ni soldes, ni autres données de la ressource complète.

Le serveur construit ces résumés avec les jointures de la requête de lecture.
Le contrat ne demande aucune requête supplémentaire par transaction.

## Collection consolidée des opérations

`GET /v1/households/{household_id}/transactions` est la collection chronologique des opérations financières du foyer. Chaque élément possède un discriminateur `operationType` égal à `transaction` ou `transfer`.

### Transaction ordinaire

Une transaction ordinaire est représentée ainsi :

```json
{
  "operationType": "transaction",
  "id": "019c…",
  "householdId": "019c…",
  "bookingDate": "2026-08-22",
  "label": "Courses",
  "nature": "expense",
  "amount": "42.00",
  "effect": "standard",
  "economicAmount": "-42.00",
  "accountAmount": "-42.00",
  "account": {
    "id": "019c…",
    "name": "Compte courant",
    "kind": "checking",
    "archived": false
  },
  "category": {
    "id": "019c…",
    "name": "Alimentation",
    "kind": "expense",
    "archived": false
  },
  "origin": "manual",
  "note": null,
  "createdAt": "2026-08-22T10:00:00Z",
  "updatedAt": "2026-08-22T10:00:00Z"
}
```

`amount` est toujours le montant nominal strictement positif. `economicAmount` est son effet signé sur le patrimoine et `accountAmount` le montant signé appliqué au solde du compte. `effect` vaut :

- `standard` pour un revenu qui augmente le patrimoine ou une dépense qui le diminue ;
- `reversal` pour une correction de revenu, un remboursement ou une autre opération dont l'effet inverse la nature habituelle.

La conversion est définie par la table suivante :

| `nature` | `effect` | `economicAmount` |
| --- | --- | ---: |
| `income` | `standard` | `+amount` |
| `income` | `reversal` | `-amount` |
| `expense` | `standard` | `-amount` |
| `expense` | `reversal` | `+amount` |

Pour un compte d'actif, `accountAmount` est égal à `economicAmount`. Pour un compte de dette, il est égal à son opposé.

La catégorie vaut `null` lorsque la transaction n'est pas catégorisée. `origin` vaut `manual` ou `import` et ne partage ainsi pas le nom du mouvement `source` d'un transfert dans l'union des opérations.

### Transfert

Un transfert apparaît une seule fois et incorpore ses deux mouvements :

```json
{
  "operationType": "transfer",
  "id": "019c…",
  "householdId": "019c…",
  "bookingDate": "2026-08-21",
  "amount": "250.00",
  "source": {
    "transactionId": "019c…",
    "bookingDate": "2026-08-21",
    "label": "Virement épargne",
    "accountAmount": "-250.00",
    "account": {
      "id": "019c…",
      "name": "Compte courant",
      "kind": "checking",
      "archived": false
    },
    "note": null
  },
  "destination": {
    "transactionId": "019c…",
    "bookingDate": "2026-08-22",
    "label": "Virement reçu",
    "accountAmount": "250.00",
    "account": {
      "id": "019c…",
      "name": "Livret A",
      "kind": "savings",
      "archived": false
    },
    "note": null
  },
  "createdAt": "2026-08-21T10:00:00Z",
  "updatedAt": "2026-08-21T10:00:00Z"
}
```

Le montant du transfert est nominal, strictement positif et économiquement neutre pour le foyer. La date du mouvement source est sa `bookingDate` canonique et détermine son classement dans la collection consolidée. Les deux dates détaillées restent disponibles.

Le filtre `accountId` sélectionne un transfert lorsque l'un de ses deux comptes correspond. Les filtres de date utilisent sa date canonique. La recherche porte sur les libellés et notes des deux mouvements. Un filtre de catégorie exclut les transferts.

La consultation, la modification et la suppression d'un transfert continuent d'utiliser `/transfers/{transfer_id}`. Les identifiants de ses mouvements ne sont pas des destinations éditables dans le contrat du client Web.

## Saisie des montants ordinaires

La création d'un revenu ou d'une dépense exige un `amount` nominal strictement positif et un `effect` :

```json
{
  "accountId": "019c…",
  "bookingDate": "2026-08-22",
  "label": "Courses",
  "amount": "42.00",
  "effect": "standard",
  "nature": "expense",
  "categoryId": "019c…",
  "note": null
}
```

L'API dérive l'effet économique depuis `nature` et `effect`, puis le montant brut du compte depuis sa famille actif ou dette. Le client ne calcule jamais ces signes. Pendant une modification, `amount` et `effect` sont facultatifs et conservent séparément leur valeur actuelle lorsqu'ils sont absents. Une transaction ordinaire ne peut toujours pas devenir un transfert, ni l'inverse.

## Collection des comptes

`GET /v1/households/{household_id}/accounts` reste non paginé et accepte `status=active` ou `status=archived`. La valeur par défaut est `active`.

La réponse contient les comptes et les sous-totaux calculés par l'API :

```json
{
  "items": [],
  "totals": {
    "daily": "0.00",
    "savings": "0.00",
    "liabilities": "0.00"
  }
}
```

Les groupes correspondent aux types suivants :

- `daily` : `checking` et `cash` ;
- `savings` : `savings`, `investment` et `other_asset` ;
- `liabilities` : `credit_card`, `loan` et `other_liability`.

Le client classe les lignes selon `kind`, mais ne recalcule pas les sous-totaux.
Chaque sous-total additionne les `calculatedBalance` de son groupe. Un solde de dette positif représente un montant dû ; un solde négatif représente une position créditrice et conserve son signe.
Le résumé global `GET /v1/households/{household_id}/summary` reste séparé.
Chaque compte conserve `institutionId` ; le nom est résolu depuis le catalogue global stable des établissements.

La consultation individuelle retrouve un compte actif ou archivé :

```text
GET /v1/households/{household_id}/accounts/{account_id}
```

## Archivage et restauration des comptes

`DELETE /v1/households/{household_id}/accounts/{account_id}` archive uniquement un compte dont `calculatedBalance` est exactement nul. Un autre solde produit un conflit `account_balance_not_zero`.

La restauration utilise :

```text
POST /v1/households/{household_id}/accounts/{account_id}/restore
```

Elle retourne le compte actif. Restaurer un compte déjà actif retourne aussi ce compte afin que l'opération soit idempotente.

## Soldes de rapprochement

Le solde initial et tout nouveau solde doivent être antérieurs ou égaux à la date actuelle dans le fuseau horaire du foyer. Un nouveau solde ajouté à un compte existant doit également être strictement postérieur au solde le plus récent.

Une correction utilise :

```text
PATCH /v1/households/{household_id}/accounts/{account_id}/balances/{balance_id}
```

Le corps accepte `amount`, `balanceDate` ou les deux :

```json
{
  "amount": "1250.00",
  "balanceDate": "2026-08-22"
}
```

Au moins un champ doit être fourni. La correction conserve la source originale et accepte toute date non future qui ne crée pas de doublon pour le compte. Une correction peut donc changer le solde qui sert de point d'ancrage le plus récent.

Les problèmes propres aux soldes et à l'archivage sont disponibles :

| Disponibilité | Statut | Suffixe de `type`          | `code`                     |
| ------------- | -----: | -------------------------- | -------------------------- |
| Disponible    |    404 | `balance-not-found`        | `balance_not_found`        |
| Disponible    |    409 | `account-balance-not-zero` | `account_balance_not_zero` |
| Disponible    |    409 | `duplicate-balance-date`   | `duplicate_balance_date`   |

Les dates futures et les dates qui ne sont pas postérieures au dernier solde utilisent `validation-error` avec respectivement les codes de champ `balance_date_in_future` et `balance_date_not_after_latest`.

## Catalogue global d'établissements

Le contrat de l'[ADR-0008](adr/0008-global-financial-institution-catalog.md) est désormais disponible :

```text
GET /v1/institutions
```

La réponse est une collection non paginée et ordonnée par nom :

```json
[
  {
    "id": "019c…",
    "name": "Établissement exemple"
  }
]
```

Les routes de création, modification et archivage propres au foyer ont disparu.
Les entrées existantes sont regroupées sans distinction de casse et les comptes sont rattachés à leur entrée globale. Une installation neuve commence avec un catalogue vide tant que l'administrateur n'a pas appliqué le catalogue initial fourni côté serveur ; l'absence d'établissement ne bloque jamais un compte.

## Catégories et icônes

Le contrat des catégories ne reçoit pas de métadonnée d'icône pendant le MVP.
Le client garantit un pictogramme neutre pour toute catégorie. Cette décision évite de rendre publique une identité d'icône avant qu'un catalogue stable ou un besoin d'administration existe.

## État de l'implémentation

Les quatre premiers lots sont disponibles.

1. catalogue global d'établissements : disponible ;
2. validations de date et correction des soldes : disponibles ;
3. comptes archivés, restauration et sous-totaux : disponibles ;
4. collection consolidée, montants, résumés incorporés et pagination : disponible.

Le client conserve le texte CSV et son format depuis la [prévisualisation](api.md#prévisualisation-dun-relevé-csv) jusqu'à la [confirmation](api.md#confirmation-dun-relevé-csv). Il renvoie ces deux champs avec le nom du fichier et la sélection des lignes valides. Pour chaque ligne, il transmet le numéro de ligne, la nature et l'effet choisis. Le signe du fichier ne détermine pas à lui seul ces deux choix. La réponse distingue les lignes importées des doublons et indique l'identifiant associé à chacune. Une nouvelle tentative avec le même texte sur le même compte conserve les identifiants des lignes déjà importées.

## Patrimoine par établissement

`GET /v1/households/{household_id}/net-worth/by-institution` retourne le patrimoine actuel du foyer en une réponse non paginée. La devise `currency` s'applique à tous les montants, transmis en chaînes décimales exactes.

Chaque élément de `groups` correspond à un `institutionId` du [catalogue global](#catalogue-global-détablissements), qui fournit le nom de l'établissement. Les groupes suivent l'ordre croissant des UUID. Les comptes sans établissement forment un seul groupe avec `institutionId: null`, placé en dernier. Aucun groupe vide n'est renvoyé.

Chaque compte actif apparaît une seule fois dans `accounts`, même si son solde est nul. Les comptes archivés sont exclus. Les comptes sont triés par `name` croissant, en respectant la casse, puis par `id` croissant. L'identifiant `id` permet de consulter le [compte source](#collection-des-comptes). Le champ `kind` indique son type.

- `calculatedBalance` est le solde brut calculé du compte, rapprochement et opérations ultérieures inclus.
- `economicBalance` est sa contribution signée. Elle inverse le signe de `calculatedBalance` pour `credit_card`, `loan` et `other_liability`, et le conserve pour les autres types.
- `assets` additionne les contributions positives du groupe et `liabilities` la valeur absolue des contributions négatives. Un découvert augmente donc les dettes et une carte créditrice augmente les actifs.
- `netWorth` vaut `assets - liabilities`. À état des données identique, chacune des trois sommes sur les groupes est égale au total correspondant du [résumé global](api.md#patrimoine).

Dans cet exemple de réponse `200 OK`, le foyer détient 104,2467 USD d'actifs et 22,50 USD de dettes, soit un patrimoine net de 81,7467 USD.

```json
{
  "currency": "USD",
  "groups": [
    {
      "institutionId": "019d9000-0000-7000-8000-000000000001",
      "assets": "100.1233",
      "liabilities": "20.0000",
      "netWorth": "80.1233",
      "accounts": [
        {
          "id": "019d9000-0000-7000-8000-000000000011",
          "name": "Checking",
          "kind": "checking",
          "calculatedBalance": "100.1233",
          "economicBalance": "100.1233"
        },
        {
          "id": "019d9000-0000-7000-8000-000000000012",
          "name": "Loan",
          "kind": "loan",
          "calculatedBalance": "20.0000",
          "economicBalance": "-20.0000"
        }
      ]
    },
    {
      "institutionId": "019d9000-0000-7000-8000-000000000002",
      "assets": "0",
      "liabilities": "2.5000",
      "netWorth": "-2.5000",
      "accounts": [
        {
          "id": "019d9000-0000-7000-8000-000000000013",
          "name": "Overdraft",
          "kind": "checking",
          "calculatedBalance": "-2.5000",
          "economicBalance": "-2.5000"
        }
      ]
    },
    {
      "institutionId": null,
      "assets": "4.1234",
      "liabilities": "0",
      "netWorth": "4.1234",
      "accounts": [
        {
          "id": "019d9000-0000-7000-8000-000000000014",
          "name": "Cash",
          "kind": "cash",
          "calculatedBalance": "4.1234",
          "economicBalance": "4.1234"
        }
      ]
    }
  ]
}
```

Sans compte actif, le foyer conserve sa devise et reçoit `200 OK`.

```json
{"currency": "USD", "groups": []}
```

Les [erreurs Problem Details](api.md#erreurs) utilisent `application/problem+json`. Un identifiant de foyer mal formé produit `400 invalid_request` avec `errors[0].location` égal à `path`. Un UUID valide sans foyer correspondant produit `404 household_not_found`. Une erreur interne produit `500 internal_error`.

## Patrimoine historique

La [série historique](api.md#patrimoine-historique) applique les règles de l’[ADR-0010](adr/0010-historical-net-worth.md). Le [résumé actuel](api.md#patrimoine) reste inchangé.

### Requête

```text
GET /v1/households/{household_id}/net-worth/history?dateFrom=2026-08-01&dateTo=2026-08-04&granularity=day
```

Les trois paramètres sont obligatoires. `dateFrom` et `dateTo` sont des dates civiles incluses au format `YYYY-MM-DD`, avec `dateFrom ≤ dateTo ≤ aujourd’hui`. Le serveur détermine la date courante une seule fois dans le fuseau du foyer. Chaque jour civil compte une fois, même au changement d’heure. Le point du jour tient compte des écritures déjà enregistrées à la lecture.

| `granularity` | Dates des points, par ordre croissant | Limite par requête |
|---|---|---|
| `day` | Chaque jour, y compris les jours sans mouvement | 366 jours inclus |
| `month` | Dernier jour de chaque mois civil dans la période, limité à `dateTo` pour le dernier mois | 120 mois touchés, même partiellement |

Deux bornes égales donnent un seul point. Du 15 janvier au 10 mars 2026, `month` donne le 31 janvier, le 28 février et le 10 mars. Chaque point représente le solde de fin de journée à sa date. La série est renvoyée en entier, sans pagination ni troncature. Ces limites s’appliquent par requête. Le front choisit la période, la granularité et la présentation.

### Réponse

Pour le [remboursement de prêt de l’ADR-0010](adr/0010-historical-net-worth.md#remboursement-de-prêt-sur-deux-jours), la requête ci-dessus donne `200 OK`.

```json
{
  "currency": "EUR",
  "timezone": "Europe/Paris",
  "dateFrom": "2026-08-01",
  "dateTo": "2026-08-04",
  "granularity": "day",
  "complete": false,
  "points": [
    { "date": "2026-08-01", "missingAccountCount": 1, "assets": null, "liabilities": null, "netWorth": null },
    { "date": "2026-08-02", "missingAccountCount": 0, "assets": "1000", "liabilities": "300", "netWorth": "700" },
    { "date": "2026-08-03", "missingAccountCount": 0, "assets": "1000", "liabilities": "300", "netWorth": "700" },
    { "date": "2026-08-04", "missingAccountCount": 0, "assets": "900", "liabilities": "200", "netWorth": "700" }
  ]
}
```

Pour chaque date, `missingAccountCount` indique combien de comptes du foyer, y compris archivés, n’ont encore aucun rapprochement. Si ce nombre est positif, les trois montants valent `null` et le client laisse une interruption dans la courbe. Sinon, le serveur fournit les trois montants en chaînes décimales exactes, y compris pour un zéro connu (`"0"`). Il calcule `netWorth = assets - liabilities` dans la devise du foyer.

Un foyer sans compte reçoit une série complète avec trois montants à zéro (`"0"`) à chaque date. L’archivage et la restauration conservent les valeurs passées du compte. Chaque lecture tient compte des corrections et des suppressions, y compris pour les périodes antérieures.

Les actifs incluent les fonds en transit entre débit et crédit. Si le crédit précède le débit, le montant équivalent est temporairement inclus dans les dettes. Pour les investissements, le dernier relevé est ajusté des versements et retraits connus jusqu’à la date du point.

`complete` vaut `true` si et seulement si chaque point renvoyé est calculable. Même si tous les points sont inconnus, la réponse conserve toutes les dates et le statut `200`. Une série complète ne garantit ni que tous les relevés ont été importés ni que les investissements ont été réévalués au prix du marché.

### Erreurs

Les [Problem Details RFC 9457](api.md#erreurs) utilisent `application/problem+json` et le préfixe de type `urn:beehive-vault:problem:`.

| HTTP | Suffixe de `type` | `code` | Cas |
|---:|---|---|---|
| 400 | `invalid-request` | `invalid_request` | Identifiant du foyer illisible |
| 404 | `household-not-found` | `household_not_found` | Foyer inexistant |
| 422 | `validation-error` | `validation_error` | Paramètres de requête invalides |

Pour `422`, chaque entrée de `errors` contient `location: "query"`, un `detail` et les champs suivants.

| `pointer` | `code` de champ | Règle |
|---|---|---|
| `#/dateFrom`, `#/dateTo` ou `#/granularity` | `invalid_value` | Paramètre requis absent, date invalide ou granularité autre que `day` ou `month` |
| `#/dateFrom` | `invalid_date_range` | Début après la fin |
| `#/dateFrom` ou `#/dateTo` | `date_in_future` | Borne postérieure à aujourd’hui dans le fuseau du foyer |
| `#/dateTo` | `history_range_too_large` | Plus de 366 jours en mode `day` ou de 120 mois en mode `month` |
