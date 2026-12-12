# Contrats API du nouveau client Web

- Statut : disponible, sauf [authentification et accès aux foyers](#authentification-et-accès-aux-foyers) (proposition)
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

## Authentification et accès aux foyers

**Proposition API-15, non disponible.** Aujourd’hui, [l’API locale](api.md#foyers) ne contrôle pas les accès et retourne tous les foyers.

L’[ADR-0011](adr/0011-household-access.md) distingue les décisions du propriétaire des hypothèses techniques. L’administrateur crée les comptes locaux et réinitialise les mots de passe par commande, hors du contrat Web. Chaque personne utilise ses propres identifiants, même dans un foyer partagé. À la reprise puis pour chaque ajout ou retrait manuel, le propriétaire de l’installation valide explicitement les rattachements et l’administrateur les applique localement. Les invitations et les rôles sont reportés.

### Transport de la session

Le navigateur appelle uniquement `/api/…` sur son origine HTTPS. Nuxt relaie vers `/v1/…` sur l’API privée, y compris pour `/session`. Il conserve méthode, paramètres, corps, statut, type de contenu et Problem Details, sans redirection HTML sur erreur.

- Rust émet un cookie opaque `__Host-vault`, avec `Secure`, `HttpOnly`, `SameSite=Lax`, `Path=/` et sans `Domain`. Nuxt relaie uniquement ce cookie de session dans les deux sens (`Cookie` et `Set-Cookie`). Aucune identité déclarée par le navigateur dans un en-tête ou un corps ne vaut authentification.
- Pour chaque `POST`, `PATCH` ou `DELETE`, connexion et déconnexion comprises, Nuxt transmet sans modification l’en-tête `Origin` du navigateur. Rust exige sa correspondance exacte avec l’origine Web configurée avant tout effet. Une origine absente, `null` ou différente est refusée pour prévenir les requêtes intersites. Les lectures ne modifient aucun état métier.
- Rust renvoie `Cache-Control: no-store` sur les échanges privés, erreurs comprises. Nuxt le conserve et ne partage aucun état entre requêtes de rendu serveur. Aucun mot de passe, cookie ou contenu financier dans les journaux, les URL de connexion ou le stockage local.

### Cycle de vie proposé

| Navigateur → Nuxt | Nuxt → Rust | Réponse et effet |
|---|---|---|
| `POST /api/session` | `POST /v1/session` | Corps JSON avec `login` et `password` obligatoires et `rememberMe` booléen facultatif. Après vérification, révoquer la session présentée, générer un nouveau cookie et répondre `201` avec la session. Un échec ne crée aucune session |
| `GET /api/session` | `GET /v1/session` | `200` avec la même représentation, sans renouvellement, ou `401` |
| `DELETE /api/session` | `DELETE /v1/session` | Révoquer uniquement la session courante côté serveur et effacer le cookie avec les mêmes attributs et `Max-Age=0`. Répondre `204` sans corps, même si la session est déjà absente, expirée ou révoquée |

Les réponses de connexion et de consultation contiennent `user.id` (UUID stable), `contextId` (UUID public renouvelé à chaque connexion) et `expiresAt` (instant UTC). Le secret de session reste dans le cookie.

Pour l’instant, le propriétaire retient deux durées configurables séparément côté serveur et une échéance fixe par session. Rust calcule `expiresAt` une seule fois à l’ouverture en ajoutant à l’instant de connexion la durée du mode choisi. Seules les valeurs des deux durées restent à définir avant implémentation. Le client transmet uniquement le choix « Se souvenir de moi ».

| `rememberMe` | Durée configurée | Cookie émis à la connexion |
|---|---|---|
| Absent ou `false` | Ordinaire, courte | Cookie de session sans `Max-Age` ni `Expires` |
| `true` | Persistante, plus longue | Cookie persistant avec `Max-Age` égal à la durée en secondes, pour reprendre après réouverture du navigateur |

Dans les deux cas, aucune activité ne prolonge la session. Dès `now >= expiresAt` ou après révocation, toute nouvelle requête protégée exige une reconnexion, même si le navigateur présente encore le cookie. Une réinitialisation administrative du mot de passe révoque immédiatement toutes les sessions de ce compte, y compris les sessions mémorisées, sans modifier ses rattachements.

Pour éviter qu’un ancien onglet utilise la nouvelle session d’un autre utilisateur, le client garde `contextId` en mémoire et l’envoie dans `X-Session-Context` sur les routes métier et la déconnexion. Nuxt le transmet tel quel. Si la session est valide, Rust exige la correspondance avant de traiter la demande. Cet identifiant ne donne aucun droit à lui seul. L’ouverture et la consultation de session ne le demandent pas.

### Autorisation des opérations

Les chemins ci-dessous sont relatifs à `/v1` côté Rust. Après le contrôle d’origine applicable, Rust vérifie la session, son contexte, puis le rattachement de l’identité au foyer du chemin avant toute recherche de ressource ou validation dépendant de ses données. Dans un foyer partagé, chaque personne rattachée dispose des mêmes droits sur les données communes, quel que soit l’auteur de l’opération. Le retrait d’un rattachement ne modifie aucun autre accès.

| Ressource | Lecture | Écriture |
|---|---|---|
| `/households` | Liste limitée aux rattachements de l’identité connectée | Toute identité connectée peut créer un foyer, initial ou supplémentaire. L’API rattache automatiquement le créateur issu de la session dans la même transaction |
| `/households/{household_id}` | Détail réservé à l’identité rattachée | Aucune modification du foyer ni gestion des accès par ce contrat |
| Comptes actifs et archivés, rapprochements, catégories, transactions et transferts du foyer | Listes, détails, historiques, résumés incorporés et totaux réservés à l’identité rattachée | Même exigence pour toute mutation existante, y compris archivage, restauration, correction et suppression |
| `accounts/{account_id}/imports/csv` sous le foyer | `POST …/preview` exige l’accès au foyer et un compte actif de ce foyer, sans écriture | `POST …/confirm` vérifie de nouveau ces conditions avant toute insertion ou restitution d’un doublon |
| Rapports du foyer | `summary`, `net-worth/by-institution`, `net-worth/history`, `monthly-flows/{month}` et leurs sources exigent le même rattachement | Lecture seule |
| `/institutions` | Catalogue global accessible avec une session, même sans foyer | Aucune écriture HTTP |

Conserver les [règles métier existantes](api.md). Limiter au foyer demandé les jointures, filtres, agrégats, références du corps et les deux comptes d’un transfert, même si l’identité a accès à plusieurs foyers. Un identifiant extérieur est traité comme inexistant dans ce foyer. Les sondes techniques `/healthz` et `/readyz` restent hors du contrat de session.

### Refus et reprise du foyer actif

Appliquer les [Problem Details RFC 9457](api.md#erreurs) avec `application/problem+json`, le préfixe `urn:beehive-vault:problem:` et un `status` identique au statut HTTP. Les réponses `401` incluent `WWW-Authenticate: Session realm="vault"`, transmis par Nuxt.

| HTTP | Suffixe de `type` | `code` | Cas et action du client |
|---:|---|---|---|
| 401 | `invalid-credentials` | `invalid_credentials` | Connexion refusée, même message pour un identifiant inconnu ou un mot de passe incorrect |
| 401 | `authentication-required` | `authentication_required` | Session absente, inconnue, expirée ou révoquée. Effacer l’état privé et reprendre à la connexion |
| 403 | `untrusted-origin` | `untrusted_origin` | Origine refusée. Signaler l’échec sans réessayer automatiquement |
| 409 | `session-changed` | `session_changed` | Session valide mais contexte manquant ou différent. Vider l’ancien état et consulter à nouveau la session |
| 404 | `household-not-found` | `household_not_found` | Même réponse pour un foyer inexistant, interdit ou retiré. Si le foyer actif est concerné, abandonner ce contexte et recharger la liste |

Le dernier code existe déjà. Aucun détail ne distingue les trois causes. Dans un foyer autorisé, un compte extérieur dans le chemin donne `404 account_not_found`, une référence de compte invalide dans un transfert donne `422 validation_error` avec le code de champ `invalid_account`. Ces erreurs ne remettent pas en cause le foyer actif.

1. Au démarrage, garder un écran neutre jusqu’à la consultation de session puis, si elle réussit, charger `GET /api/households`. Après connexion, utiliser directement la session reçue. Garder le tableau non paginé actuel, trié par nom sans distinction de casse, puis date de création et UUID. Une panne de session ou de liste propose « Réessayer ». Seul `200 []` ouvre la création initiale.
2. Activer automatiquement l’unique foyer. Avec plusieurs foyers, restaurer le dernier UUID mémorisé pour cette identité s’il figure dans la liste, sinon l’oublier et proposer la sélection. Ignorer l’ancien choix local sans identité. Un changement ouvre la vue d’ensemble. Après création initiale ou supplémentaire, activer le foyer créé et proposer le premier compte. Les pages Web gardent leurs URL sans UUID de foyer.
3. En quittant un contexte, retirer ses vues, caches et saisies privées, y compris le CSV. Annuler les appels en cours ou ignorer leurs réponses tardives. Ne jamais rejouer une écriture dans un autre contexte. En cas de perte du foyer actif, oublier son UUID et réappliquer les règles de liste avec la même session.
4. À la déconnexion, masquer immédiatement les données privées et prévenir les autres onglets. En cas de panne réseau, indiquer que la révocation reste à confirmer et proposer de réessayer. Après `204`, oublier la préférence locale et revenir à la connexion.

### Échanges fictifs via Nuxt

Alice et Bob partagent Home. Bob a aussi accès à Cabin. Les deux se connectent au même instant sur des appareils distincts. Chaque navigateur joint ensuite automatiquement son propre cookie. Les extraits omettent les en-têtes répétitifs.

Les paramètres entre doubles accolades remplacent les valeurs encore à définir. `{{ordinaryExpiresAt}}` et `{{persistentExpiresAt}}` représentent les instants UTC obtenus en ajoutant à l’heure de connexion la durée ordinaire et la durée persistante respectivement. `{{persistentSeconds}}` représente cette dernière durée en secondes entières.

Alice laisse « Se souvenir de moi » décoché.

```http
POST /api/session HTTP/1.1
Origin: https://vault.example
Content-Type: application/json

{"login":"alice","password":"<fictional-alice-password>","rememberMe":false}

HTTP/1.1 201 Created
Content-Type: application/json
Cache-Control: no-store
Set-Cookie: __Host-vault=opaque-alice; Path=/; Secure; HttpOnly; SameSite=Lax

{
  "user": {"id":"019d9000-0000-7000-8000-000000000001"},
  "contextId":"019d9000-0000-7000-8000-000000000010",
  "expiresAt":"{{ordinaryExpiresAt}}"
}
```

Bob coche « Se souvenir de moi ».

```http
POST /api/session HTTP/1.1
Origin: https://vault.example
Content-Type: application/json

{"login":"bob","password":"<fictional-bob-password>","rememberMe":true}

HTTP/1.1 201 Created
Content-Type: application/json
Cache-Control: no-store
Set-Cookie: __Host-vault=opaque-bob; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age={{persistentSeconds}}

{
  "user": {"id":"019d9000-0000-7000-8000-000000000002"},
  "contextId":"019d9000-0000-7000-8000-000000000020",
  "expiresAt":"{{persistentExpiresAt}}"
}
```

Avant l’échéance ordinaire, `GET /api/session` donne à chacun `200 OK` avec son propre JSON de connexion, sans changer `expiresAt`. Bob retrouve Cabin puis Home dans sa liste et choisit entre eux en l’absence de préférence valide. Alice active automatiquement son unique foyer.

```http
GET /api/households HTTP/1.1
X-Session-Context: 019d9000-0000-7000-8000-000000000010

HTTP/1.1 200 OK
Content-Type: application/json

[
  {
    "id":"019d9000-0000-7000-8000-000000000101",
    "name":"Home",
    "baseCurrency":"EUR",
    "timezone":"Europe/Paris",
    "createdAt":"2026-12-01T10:00:00Z",
    "updatedAt":"2026-12-01T10:00:00Z"
  }
]
```

Après validation du propriétaire, l’administrateur retire uniquement le rattachement d’Alice à Home. Le rapport devient inaccessible pour elle. Sa liste suivante donne `200 []` et ouvre la création d’un premier foyer accessible. Avec son cookie et son propre contexte, Bob reçoit toujours `200 OK` pour ce même rapport et conserve ses deux foyers.

```http
GET /api/households/019d9000-0000-7000-8000-000000000101/summary HTTP/1.1
X-Session-Context: 019d9000-0000-7000-8000-000000000010

HTTP/1.1 404 Not Found
Content-Type: application/problem+json

{
  "type":"urn:beehive-vault:problem:household-not-found",
  "title":"Household not found",
  "status":404,
  "code":"household_not_found"
}
```

À `{{ordinaryExpiresAt}}`, la session d’Alice expire. Celle de Bob reste valide.

```http
GET /api/session HTTP/1.1

HTTP/1.1 401 Unauthorized
WWW-Authenticate: Session realm="vault"
Content-Type: application/problem+json

{
  "type":"urn:beehive-vault:problem:authentication-required",
  "title":"Authentication required",
  "status":401,
  "code":"authentication_required"
}
```

Bob se déconnecte avant `{{persistentExpiresAt}}`. Seule la session de cet appareil est révoquée et son cookie persistant est effacé. Répéter cette demande après expiration donne la même réponse.

```http
DELETE /api/session HTTP/1.1
Origin: https://vault.example
X-Session-Context: 019d9000-0000-7000-8000-000000000020

HTTP/1.1 204 No Content
Set-Cookie: __Host-vault=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0
```

### Matrice de tests à implémenter

Alice et Bob ont chacun un compte local et des sessions distinctes. Chaque scénario repart d’Alice rattachée à **Home** et de Bob rattaché à **Cabin**, sauf indication contraire. Chaque foyer a un compte bancaire, une catégorie et des opérations distinctes. Pour la reprise et chaque ajout ou retrait manuel, le propriétaire valide les couples (identité, foyer) et l’administrateur applique localement les changements validés.

Pour le scénario où le retrait d’accès et le transfert sont concurrents, prévoir deux comptes actifs distincts dans Home, `Checking` (source) et `Savings` (destination).

Vérifier la décision de Rust directement sur `/v1`, puis le même échange via `/api` et son effet dans le navigateur. Comparer statut, en-têtes utiles et corps. Pour chaque refus, vérifier en base l’absence d’écriture métier, y compris partielle.

| Scénario | Résultat API attendu | Contrôle Nuxt et navigateur |
|---|---|---|
| Création des comptes locaux par l’administrateur sur une installation neuve | Chaque connexion donne `201` avec un `user.id` distinct, puis liste `200 []` | Aucun accès implicite ni inscription par le navigateur |
| Bob se connecte en premier après reprise de Home pour Alice | Bob ne voit que Cabin. Home conserve son UUID et ses données pour Alice | Aucun choix local ne permet de réclamer Home |
| Reprise de Home pour Alice et Bob, de Cabin pour Bob, exécutée deux fois | Alice voit Home, Bob voit Cabin puis Home, sans doublons. Les deux peuvent lire et écrire dans Home | Activer Home pour Alice. Proposer le choix à Bob sans préférence valide. Une dépense saisie par Alice est comptée une fois dans les flux du mois de Home consultés par Bob |
| Reprise répétée avec Home sans attribution confirmée | Home est conservé sans doublon et invisible aux deux identités | Un ancien choix Home est oublié |
| Connexion incorrecte puis correcte | `401 invalid_credentials`, puis `201` avec une nouvelle session. Consultation `200` | Même erreur pour un login inconnu. Cookie transmis, aucun secret dans le JSON de réponse |
| Connexion avec `rememberMe` absent, puis `false`, puis `true`. Répéter en faisant varier une seule durée à la fois | À la connexion, `expiresAt` vaut l’instant de connexion plus la durée ordinaire dans les deux premiers cas et la durée persistante dans le dernier. Ni les lectures, ni les écritures, ni un changement de configuration ne décalent cette échéance | Nuxt conserve les attributs du cookie. Seul le dernier cas a un `Max-Age` égal à la durée persistante en secondes. Avec ce cookie conservé, reprendre la session puis vérifier la liste après réouverture |
| Cookie absent ou présenté à l’échéance exacte ou après révocation, dans les deux modes | Consultation, liste, rapport et écriture donnent `401 authentication_required` | Retour à la connexion, sans création ni données en cache |
| Réinitialisation administrative du mot de passe d’Alice, connectée sur deux appareils, dont un avec mémorisation | Dès la réinitialisation, les deux cookies donnent `401 authentication_required` avant leur échéance. L’ancien mot de passe donne `401 invalid_credentials`. Le nouveau retrouve le même `user.id` et les mêmes foyers | Reconnexion exigée sur les deux appareils. Bob reste connecté |
| Alice sans rattachement, puis création de Home sur une installation neuve | `200 []`, puis `201`. Seule Alice retrouve Home | Création initiale, activation une seule fois, puis ajout du premier compte |
| Alice et Bob partagent uniquement Home. Bob crée Cabin depuis le menu | `201`, puis Bob voit Cabin et Home. Alice voit toujours Home seul. Tous deux peuvent toujours modifier les données de Home | Activer Cabin pour Bob et proposer le premier compte. Alice reste sur Home |
| Alice puis Bob sur le même navigateur | Chaque liste contient son seul foyer | Activer Cabin pour Bob sans afficher Home, même brièvement |
| Alice a aussi accès à Cabin, avec puis sans choix valide | `200`, Cabin puis Home pour Alice, Cabin seul pour Bob | Restaurer le choix valide, sinon proposer la sélection. Une panne de liste propose « Réessayer » |
| Alice sur Home, Bob sur Cabin | Lecture des comptes, création d’une transaction, aperçu et confirmation CSV, lecture des rapports autorisés | Les comptes, montants, totaux et sources correspondent au seul foyer demandé |
| Alice sur Cabin et Bob sur Home, puis UUID inconnu | Même `404 household_not_found` pour détail, collections imbriquées, écritures, deux étapes CSV et chaque rapport | Aucun nom, total, doublon ou indice sur l’existence du foyer |
| Alice utilise sous Home le compte de Cabin, avant puis après son rattachement à Cabin | Détail et import donnent `404 account_not_found`. Transfert vers ce compte refusé avec `422 validation_error` dans les deux cas | Conserver Home, aucun mouvement créé |
| Alice et Bob ont les deux foyers. Alice perd Home entre aperçu et confirmation d’un import dans Home | Pour Alice, confirmation `404 household_not_found`, session `200`, liste limitée à Cabin. Bob peut toujours lire et écrire dans Home | Effacer CSV et données de Home, ignorer une réponse tardive, ouvrir la vue d’ensemble de Cabin sans rejouer l’import |
| Retrait de Home en concurrence avec un transfert valide | Si le retrait est validé en premier, `404 household_not_found` et aucun mouvement. Sinon, les deux mouvements sont conservés | Après le retrait, la prochaine lecture de Home échoue dans toutes les sessions d’Alice |
| Home est aussi partagé avec Bob. Alice perd son dernier accès pendant la consultation d’un rapport de Home | Pour Alice, rapport suivant `404 household_not_found`, puis liste `200 []`. Pour Bob, rapport `200` et liste inchangée | Retirer le rapport et ouvrir la création, sans déconnecter Alice ni interrompre Bob |
| Changement de session dans un autre onglet avant une écriture | `409 session_changed` pour l’ancien contexte | Reprendre depuis la session, sans envoyer de nouveau la saisie |
| Origine étrangère ou absente sur connexion, import ou déconnexion | `403 untrusted_origin` | Aucune session ouverte ou fermée, aucune nouvelle tentative automatique |
| Alice connectée sur deux appareils se déconnecte deux fois sur celui avec mémorisation, puis présente l’ancien cookie | Deux `204`, puis `401 authentication_required`. La session d’Alice sur le second appareil reste utilisable | Suppression du cookie persistant et des données privées, retour à la connexion |
