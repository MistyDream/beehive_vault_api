# API du socle financier

Toutes les routes métier sont préfixées par `/v1` et utilisent JSON. Les UUID sont générés par l'application et les montants décimaux sont transmis sous forme de chaînes afin de préserver leur précision.

Les [contrats du nouveau client Web](client-contracts.md) détaillent les représentations stabilisées utilisées par le client. Le présent document reste la référence synthétique du comportement actuellement disponible.

## Pagination

Les collections paginées acceptent `page` et `limit`. `page` commence à 1 et vaut 1 par défaut. `limit` vaut 50 par défaut et accepte une valeur comprise entre 1 et 200. L'offset PostgreSQL est calculé en interne et n'appartient pas au contrat HTTP.

Les collections des transactions et des transferts retournent une enveloppe `items`, `page`, `limit` et `total`. `total` compte exactement les éléments correspondant aux filtres avant pagination. Le client déduit l'existence d'une page suivante ; aucun membre `hasMore` n'est retourné. Les autres collections conservent la représentation indiquée dans leur section. Ce contrat est détaillé dans les [contrats du client](client-contracts.md#pagination).

## Erreurs

Les routes métier retournent leurs erreurs au format Problem Details de la RFC 9457 avec le type de contenu `application/problem+json`. Les routes techniques `/healthz` et `/readyz` conservent leur représentation dédiée.

Chaque réponse contient :

- `type`, l'identité canonique et stable du problème sous la forme `urn:beehive-vault:problem:<type>` ;
- `title`, son résumé stable en anglais ;
- `status`, identique au statut HTTP ;
- `code`, une extension stable en `snake_case` qui simplifie le routage côté client ;
- `detail`, uniquement lorsqu'une explication sûre et utile existe pour cette occurrence ;
- `errors`, uniquement pour détailler une ou plusieurs valeurs invalides.

`instance` est omis tant que l'API ne produit pas d'identifiant d'occurrence exploitable. Le client utilise `type` comme identité canonique, peut utiliser `code` comme raccourci et n'interprète jamais `title` ou `detail` comme des identifiants.

Chaque entrée de `errors` contient `location` (`body`, `path` ou `query`), `pointer` sous forme de fragment JSON Pointer, `code` et `detail`. Par exemple :

```json
{
  "type": "urn:beehive-vault:problem:validation-error",
  "title": "Request validation failed",
  "status": 422,
  "detail": "One or more request values are invalid.",
  "code": "validation_error",
  "errors": [
    {
      "location": "body",
      "pointer": "#/baseCurrency",
      "code": "invalid_value",
      "detail": "The value has an invalid format or type."
    }
  ]
}
```

Un JSON mal formé ou un paramètre de chemin illisible produit `400`. Une valeur bien formée mais invalide sémantiquement produit `422`. Les ressources absentes produisent `404`, y compris lorsqu'un foyer parent d'une collection imbriquée n'existe pas. Les conflits métier produisent `409`, un type de contenu non pris en charge `415`, un corps trop volumineux `413`, une méthode non prise en charge `405` et une route inconnue `404`.

Le catalogue stable des problèmes généraux et métier est le suivant. La valeur complète de `type` s'obtient en préfixant son suffixe par `urn:beehive-vault:problem:`.

| Statut | Suffixe de `type` | `code` |
| ---: | --- | --- |
| 400 | `invalid-request` | `invalid_request` |
| 404 | `route-not-found` | `route_not_found` |
| 404 | `household-not-found` | `household_not_found` |
| 404 | `institution-not-found` | `institution_not_found` |
| 404 | `account-not-found` | `account_not_found` |
| 404 | `balance-not-found` | `balance_not_found` |
| 404 | `category-not-found` | `category_not_found` |
| 404 | `transaction-not-found` | `transaction_not_found` |
| 404 | `transfer-not-found` | `transfer_not_found` |
| 405 | `method-not-allowed` | `method_not_allowed` |
| 409 | `duplicate-institution-name` | `duplicate_institution_name` |
| 409 | `duplicate-category-name` | `duplicate_category_name` |
| 409 | `duplicate-balance-date` | `duplicate_balance_date` |
| 409 | `account-kind-change-forbidden` | `account_kind_change_forbidden` |
| 409 | `transfer-movement-update-forbidden` | `transfer_movement_update_forbidden` |
| 409 | `transfer-movement-delete-forbidden` | `transfer_movement_delete_forbidden` |
| 409 | `imported-transaction-fields-immutable` | `imported_transaction_fields_immutable` |
| 413 | `payload-too-large` | `payload_too_large` |
| 415 | `unsupported-media-type` | `unsupported_media_type` |
| 422 | `validation-error` | `validation_error` |
| 500 | `internal-error` | `internal_error` |

Les corps JSON ignorent les membres inconnus afin de préserver la compatibilité ascendante. Les détails SQL et autres informations internes ne sont jamais exposés. Le catalogue et les principes de stabilité sont définis dans l'[ADR-0007](adr/0007-rfc-9457-problem-details.md).

## Foyers

- `POST /v1/households` crée un foyer financier ;
- `GET /v1/households` liste les foyers disponibles ;
- `GET /v1/households/{household_id}` consulte un foyer.

La liste n'est pas paginée afin que le client puisse résoudre le foyer actif en une seule requête. Elle retourne un tableau JSON, vide lorsqu'aucun foyer n'existe, ordonné par nom sans distinction de casse, puis par date de création et identifiant.

L'API ne possède pas encore d'authentification ni d'autorisation : la liste contient donc actuellement tous les foyers de l'installation locale. Une future autorisation limitera cette même collection aux foyers accessibles à l'utilisateur authentifié.

## Établissements

`GET /v1/institutions` retourne le catalogue global configuré côté serveur. La
collection n'est pas paginée, peut être vide et contient uniquement `id` et
`name`. Elle est ordonnée par nom sans distinction de casse, puis par nom et
identifiant.

Un compte référence facultativement une entrée globale avec `institutionId`.
Le client ne peut ni créer, ni renommer, ni archiver un établissement. Les
anciennes routes propres au foyer ont été retirées conformément à
l'[ADR-0008](adr/0008-global-financial-institution-catalog.md).

La maintenance du catalogue reste hors de l'API HTTP. Le binaire serveur `beehive_vault_admin` permet de lister, ajouter, renommer et importer des établissements. L'import initial est additif, réentrant et déclenché explicitement ; il ne supprime ni ne renomme les entrées déjà stockées. Son utilisation est décrite dans le [guide de développement](development.md#administrer-le-catalogue-détablissements).

La migration regroupe les anciennes entrées par nom normalisé sans distinction de casse, conserve la plus ancienne comme identité canonique et rattache les comptes existants à celle-ci. La représentation est également décrite dans les [contrats du client](client-contracts.md#catalogue-global-détablissements).

## Catégories

- `POST /v1/households/{household_id}/categories` crée une catégorie personnalisée ;
- `GET /v1/households/{household_id}/categories` liste les catégories actives ;
- `PATCH /v1/households/{household_id}/categories/{category_id}` renomme une catégorie ;
- `DELETE /v1/households/{household_id}/categories/{category_id}` l'archive.

La création d'un foyer crée atomiquement son catalogue initial de 19 catégories.
Une catégorie possède un `kind` égal à `income` ou `expense`. La liste accepte le filtre facultatif `kind`. Le type d'une catégorie est immuable après sa création.

## Comptes

- `POST /v1/households/{household_id}/accounts` crée un compte et son premier solde de rapprochement dans une même transaction PostgreSQL ;
- `GET /v1/households/{household_id}/accounts` liste les comptes actifs ou archivés avec leurs sous-totaux ;
- `GET /v1/households/{household_id}/accounts/{account_id}` consulte un compte actif ou archivé ;
- `PATCH /v1/households/{household_id}/accounts/{account_id}` modifie son nom, son type ou son établissement ;
- `DELETE /v1/households/{household_id}/accounts/{account_id}` l'archive lorsque son solde calculé est nul ;
- `POST /v1/households/{household_id}/accounts/{account_id}/restore` le restaure de manière idempotente.

Le corps de création contient `name`, `kind`, `currency`, `initialBalance` et `balanceDate`. `institutionId` est facultatif.

Les réponses d'un compte distinguent :

- `latestBalance`, le montant du rapprochement le plus récent ;
- `balanceDate`, la date de ce rapprochement ;
- `calculatedBalance`, ce montant augmenté des transactions non supprimées strictement postérieures à `balanceDate`.

Les transactions du jour du rapprochement sont considérées comme déjà incluses dans `latestBalance`.

Le type peut changer au sein d'une même famille actif ou dette. Le passage entre ces deux familles est refusé dès que le compte possède une transaction, y compris supprimée logiquement.

La liste accepte `status=active` ou `status=archived`, avec `active` par défaut. Elle retourne `items` et les sous-totaux `daily`, `savings` et `liabilities`, calculés depuis `calculatedBalance` et représentés par des chaînes décimales à quatre chiffres après le séparateur. Un statut inconnu produit une erreur de validation de requête.

Un compte archivé reste consultable mais ne peut plus être modifié ni recevoir de nouveau rapprochement avant sa restauration. L'archivage d'un compte dont `calculatedBalance` n'est pas exactement nul produit le conflit `account_balance_not_zero`.

## Soldes de rapprochement

- `POST /v1/households/{household_id}/accounts/{account_id}/balances` ajoute un solde daté ;
- `GET /v1/households/{household_id}/accounts/{account_id}/balances` retourne l'historique du plus récent au plus ancien pour un compte actif ou archivé ;
- `PATCH /v1/households/{household_id}/accounts/{account_id}/balances/{balance_id}` corrige le montant, la date ou les deux.

Le solde initial et chaque rapprochement doivent être antérieurs ou égaux à la date actuelle dans le fuseau du foyer. Un nouveau rapprochement doit aussi être strictement postérieur au dernier. Les erreurs de champ utilisent respectivement `balance_date_in_future` et `balance_date_not_after_latest`.

Le corps de correction accepte `amount`, `balanceDate` ou les deux et refuse une mise à jour vide. La source originale reste inchangée. Une date corrigée peut précéder un autre rapprochement, mais ne peut être ni future, ni déjà utilisée par le même compte. Un identifiant de solde inconnu produit `balance_not_found`.

Les sources acceptées sont `manual`, `import`, `synchronization` et `reconciliation`.

## Transactions

- `POST /v1/households/{household_id}/transactions` crée un revenu ou une dépense manuelle ;
- `GET /v1/households/{household_id}/transactions` liste les opérations financières consolidées du foyer ;
- `GET /v1/households/{household_id}/transactions/{transaction_id}` consulte une transaction ordinaire ;
- `PATCH /v1/households/{household_id}/transactions/{transaction_id}` modifie un mouvement ordinaire ;
- `DELETE /v1/households/{household_id}/transactions/{transaction_id}` le supprime logiquement.

La liste accepte `accountId`, `dateFrom`, `dateTo`, `nature`, `categoryId`, `uncategorized`, `source`, `search`, `page` et `limit`. Elle retourne une collection consolidée discriminée par `operationType`, où chaque transfert apparaît une seule fois avec ses deux mouvements. `accountId` recherche l'un ou l'autre compte d'un transfert ; sa date source sert de date canonique. `uncategorized=true` sélectionne les revenus et dépenses sans catégorie, exclut les transferts et ne peut pas être combiné avec `categoryId`.

Une transaction ordinaire incorpore les résumés de son compte et de sa catégorie, y compris lorsqu'ils sont archivés. `amount` est son montant nominal strictement positif, `effect` vaut `standard` ou `reversal`, `economicAmount` représente son effet signé sur le patrimoine et `accountAmount` son effet signé sur le compte. La création exige `amount` et `effect` ; leur modification est indépendante. La précision maximale est de quatre décimales.

Les représentations complètes et les règles de signe sont définies dans les [contrats du client](client-contracts.md#collection-consolidée-des-opérations).
Le MVP retient un pictogramme neutre côté Web plutôt qu'une métadonnée d'icône dans l'API.

## Transferts

- `POST /v1/households/{household_id}/transfers` crée atomiquement les mouvements source et destination ;
- `GET /v1/households/{household_id}/transfers` liste les transferts ;
- `GET /v1/households/{household_id}/transfers/{transfer_id}` consulte un transfert ;
- `PATCH /v1/households/{household_id}/transfers/{transfer_id}` modifie atomiquement ses deux mouvements ;
- `DELETE /v1/households/{household_id}/transfers/{transfer_id}` supprime logiquement l'ensemble.

Le montant nominal est strictement positif. Les montants signés des deux mouvements sont calculés selon leurs rôles et selon que chaque compte représente un actif ou une dette. Les dates, libellés et notes peuvent différer entre les deux mouvements.

La liste dédiée retourne l'enveloppe paginée `items`, `page`, `limit` et `total`. La collection consolidée des transactions fournit la représentation destinée à l'affichage chronologique avec un seul élément par transfert.

## Patrimoine

- `GET /v1/households/{household_id}/summary` retourne `assets`, `liabilities`, `netWorth` et `currency`.
- `GET /v1/households/{household_id}/net-worth/by-institution` retourne la devise du foyer (`currency`) et la répartition actuelle par établissement (`groups`), sans pagination.

Les deux lectures utilisent `calculatedBalance` pour chaque compte actif du foyer. Le solde économique (`economicBalance`) est l'opposé du solde calculé pour une dette et lui est égal pour un actif. Les soldes économiques positifs alimentent `assets`, les négatifs alimentent `liabilities` en valeur absolue. Le patrimoine net vaut `netWorth = assets - liabilities`.

Chaque groupe fournit `institutionId`, ces trois totaux et ses comptes sources dans `accounts`. Les groupes sont triés par UUID croissant. Le groupe `institutionId: null` rassemble les comptes sans établissement et vient en dernier s'il existe. À données identiques, la somme de chaque montant sur les groupes correspond au champ de même nom dans `/summary`.

Un foyer sans compte actif reçoit `200 OK`, par exemple `{"currency":"EUR","groups":[]}`. Un UUID illisible produit `400 invalid_request` et un foyer inconnu `404 household_not_found`. Les [contrats du client](client-contracts.md#patrimoine-par-établissement) détaillent les comptes, le tri et un exemple de répartition.

### Patrimoine historique

`GET /v1/households/{household_id}/net-worth/history?dateFrom=2026-08-01&dateTo=2026-08-04&granularity=day` retourne la série complète des fins de journée demandées, sans pagination. Les trois paramètres sont obligatoires. Les dates civiles `YYYY-MM-DD` sont incluses et respectent `dateFrom ≤ dateTo ≤ aujourd’hui` dans le fuseau du foyer.

- `day` donne un point par jour, dans la limite de 366 jours.
- `month` donne un point au dernier jour de chaque mois touché, dans la limite de 120 mois. Le dernier point tombe toujours à `dateTo`.

La réponse `200 OK` contient `currency`, `timezone`, `dateFrom`, `dateTo`, `granularity`, `complete` et les `points` par `date` croissante. Pour chaque point, `missingAccountCount` indique combien de comptes, même archivés, n’ont encore aucun rapprochement. Dès qu’il en manque un, `assets`, `liabilities` et `netWorth` valent tous `null` pour ce point et `complete` vaut `false` pour la série. Sinon, les montants sont des chaînes décimales exactes. Sans compte, les trois totaux valent zéro et la série est complète.

Chaque lecture applique les corrections et suppressions connues. Pour chaque compte, y compris les investissements, le dernier rapprochement à la date du point couvre toute sa journée. Seules les écritures non supprimées des jours suivants jusqu’au point inclus ajustent ce solde. Les signes suivent le résumé actuel. Chaque mouvement de transfert conserve sa propre date. Entre les deux dates, le montant en transit augmente les actifs si le débit arrive en premier, les dettes si le crédit arrive en premier. Les [règles de valorisation](adr/0010-historical-net-worth.md) et l’[exemple de réponse](client-contracts.md#patrimoine-historique) détaillent le calcul.

Un identifiant illisible produit `400 invalid_request` et un foyer inconnu `404 household_not_found`. Les erreurs de requête produisent `422 validation_error` au format [Problem Details](#erreurs), avec `location: "query"`.

| `pointer` | `code` de champ | Cas |
|---|---|---|
| `#/dateFrom`, `#/dateTo` ou `#/granularity` | `invalid_value` | Paramètre absent, date invalide ou granularité inconnue |
| `#/dateFrom` | `invalid_date_range` | Début après la fin |
| `#/dateFrom` ou `#/dateTo` | `date_in_future` | Borne future dans le fuseau du foyer |
| `#/dateTo` | `history_range_too_large` | Plus de 366 jours ou de 120 mois selon la granularité |

## Flux mensuels

- `GET /v1/households/{household_id}/monthly-flows/{month}` retourne le rapport d'un mois civil, où `month` respecte le format `YYYY-MM`.

Le rapport expose les bornes du mois, la devise du foyer, les revenus, les dépenses et le flux net. Les revenus et dépenses contiennent chacun un total, un nombre de transactions et une ventilation par catégorie. Une catégorie nulle représente le groupe virtuel « Non catégorisé ».

Le rapport utilise l'effet économique dérivé de la nature et de `effect`, indépendamment de la famille actif ou dette du compte. Les opérations `reversal` peuvent donc réduire le total d'une section ou d'une catégorie. Les transferts et les transactions supprimées sont exclus. Les comptes et catégories archivés restent inclus dans l'historique.

Les transactions sources d'un total sont consultées avec la collection des transactions et les mêmes bornes, nature et catégorie. Le filtre `uncategorized=true` permet de retrouver les sources du groupe sans catégorie.

## Prévisualisation d'un relevé CSV

`POST /v1/households/{household_id}/accounts/{account_id}/imports/csv/preview` analyse un relevé pour un compte actif du foyer. La prévisualisation n'enregistre ni fichier, ni configuration, ni transaction et ne modifie aucun solde.

Le corps `application/json` contient le texte CSV UTF-8 et les paramètres à appliquer à ce fichier :

```json
{
  "csv": "Booking;Description;Amount\n10/08/2026;Groceries;-12,3456\n11/08/2026;Deposit;0",
  "format": {
    "delimiter": "semicolon",
    "dateFormat": "day_month_year",
    "decimalSeparator": "comma",
    "columns": {
      "bookingDate": "Booking",
      "label": "Description",
      "amount": "Amount"
    }
  }
}
```

| Paramètre | Valeurs prises en charge |
|---|---|
| `delimiter` | `comma`, `semicolon` ou `tab`. |
| `dateFormat` | `year_month_day` pour `AAAA-MM-JJ`, `day_month_year` pour `JJ/MM/AAAA` ou `month_day_year` pour `MM/JJ/AAAA`. Les zéros initiaux sont requis. |
| `decimalSeparator` | `dot` ou `comma`. Un montant contient des chiffres ASCII, un signe facultatif et jusqu'à quatre décimales. Les séparateurs de milliers et la notation scientifique sont exclus. |
| `columns` | Noms des trois en-têtes distincts à associer à `bookingDate`, `label` et `amount`. Les espaces aux extrémités des noms sont ignorés. La casse reste significative. |

Le premier enregistrement non vide est l'en-tête. Les autres colonnes sont ignorées, mais chaque enregistrement de données doit avoir le même nombre de champs que l'en-tête. Le CSV accepte les fins de ligne LF ou CRLF, un BOM UTF-8 initial, les champs entre guillemets avec séparateurs ou retours à la ligne et les guillemets doublés. Les lignes physiques vides hors des champs entre guillemets sont ignorées. Le texte CSV est limité à 1 Mio et à 5 000 enregistrements de données. Le corps JSON complet de prévisualisation est limité à 2 Mio, échappements JSON compris.

La réponse `200 OK` conserve l'ordre du fichier. `line` indique la première ligne physique de chaque enregistrement à partir de 1. Un en-tête valide sans données donne `rows: []`.

```json
{
  "accountId": "00000000-0000-0000-0000-000000000001",
  "currency": "EUR",
  "rows": [
    {
      "status": "valid",
      "line": 2,
      "bookingDate": "2026-08-10",
      "label": "Groceries",
      "signedAmount": "-12.3456"
    },
    {
      "status": "rejected",
      "line": 3,
      "errors": [{ "code": "invalid_amount", "field": "amount" }]
    }
  ]
}
```

`currency` est la devise du compte. `signedAmount` est une chaîne décimale exacte qui conserve le signe du fichier et normalise le séparateur en point. Ce signe ne détermine pas encore la nature du mouvement, son effet économique ni l'effet sur le solde. La date est normalisée en `AAAA-MM-JJ` et le libellé est débarrassé des espaces aux extrémités. Chaque ligne rejetée expose les erreurs applicables sans recopier le texte source.

| Code de ligne | Champ | Règle |
|---|---|---|
| `column_count_mismatch` | Aucun | Le nombre de champs diffère de celui de l'en-tête. |
| `invalid_date` | `bookingDate` | La valeur ne correspond pas à une date du format configuré. |
| `date_in_future` | `bookingDate` | La date est postérieure à la date courante dans le fuseau du foyer. |
| `invalid_length` | `label` | Le libellé normalisé doit contenir entre 1 et 500 caractères. |
| `invalid_amount` | `amount` | Le montant est invalide, nul ou dépasse la limite de 16 chiffres entiers et 4 décimales. |

Les erreurs de configuration ou de fichier entier donnent un Problem Details `422 validation_error`. Le détail de champ utilise `invalid_value` pour une configuration mal formée, `empty_column_mapping` ou `duplicate_column_mapping` pour une association invalide, `missing_csv_header` ou `invalid_csv_header` pour un en-tête absent ou ambigu, `missing_csv_column` pour une colonne demandée absente, `invalid_csv_syntax` pour une structure illisible et `csv_row_limit` pour un fichier dépassant le nombre d'enregistrements autorisé. Une erreur de structure dans un enregistrement peut rendre les lignes suivantes indéterminables, donc la réponse ne fournit aucun aperçu partiel dans ce cas. Le dépassement d'une limite de taille retourne `413 payload_too_large`.

Un foyer inconnu retourne `404 household_not_found`. Un compte inconnu, archivé ou extérieur au foyer retourne `404 account_not_found`.

## Confirmation d'un relevé CSV

`POST /v1/households/{household_id}/accounts/{account_id}/imports/csv/confirm` reçoit à nouveau le texte `csv` et le `format` de prévisualisation, ainsi que le nom du fichier et les lignes que l'utilisateur confirme.

```json
{
  "csv": "Booking;Description;Amount\n10/08/2026;Groceries;-12,3456\n11/08/2026;Deposit;0",
  "format": {
    "delimiter": "semicolon",
    "dateFormat": "day_month_year",
    "decimalSeparator": "comma",
    "columns": {
      "bookingDate": "Booking",
      "label": "Description",
      "amount": "Amount"
    }
  },
  "fileName": "statement.csv",
  "rows": [
    { "line": 2, "nature": "expense", "effect": "standard" }
  ]
}
```

Chaque sélection désigne la première ligne physique d'un enregistrement valide. `nature` vaut `income` ou `expense` et `effect` vaut `standard` ou `reversal`. Ces deux choix sont requis. Le montant nominal est la valeur absolue du montant CSV. Le type du compte, la nature et l'effet déterminent le mouvement sur le compte selon les mêmes règles que pour une transaction manuelle.

L'API revalide le relevé et toute la sélection. Un fichier invalide ou une ligne sélectionnée invalide annule la requête entière. Les lignes rejetées en prévisualisation peuvent être laissées hors de la sélection. Les écritures sont atomiques, y compris lorsqu'une erreur survient en base.

La réponse `200 OK` contient un résultat par ligne dans l'ordre de la sélection.

```json
{
  "accountId": "00000000-0000-0000-0000-000000000001",
  "rows": [
    {
      "line": 2,
      "status": "imported",
      "transactionId": "00000000-0000-0000-0000-000000000002"
    }
  ]
}
```

Le statut `duplicate` renvoie l'identifiant de la transaction déjà importée, même après sa suppression logique. La confirmation peut être répétée après un délai ou exécutée simultanément. Pour un même compte, l'identité combine le SHA-256 du texte CSV UTF-8 exact et le numéro de ligne physique. Changer le nom du fichier, l'ordre de la sélection ou sa classification ne change pas cette identité. Deux lignes de contenu identique à des positions différentes restent distinctes. Modifier les octets du texte, par exemple ses fins de ligne, crée un nouveau relevé. Des relevés différents peuvent donc importer des opérations qui se recouvrent.

Les transactions sont créées sans catégorie avec l'origine `import`. La nature, la catégorie et la note sont modifiables par le parcours habituel des transactions. Le compte, la date bancaire, le libellé, le montant sur le compte et les données sources sont conservés. Une nouvelle nature peut changer l'effet affiché pour le même mouvement. La provenance interne conserve le nom du fichier, l'empreinte, le numéro de ligne, l'enregistrement CSV brut et son montant signé.

Le corps JSON complet de confirmation est limité à 2,5 Mio. Les 512 Kio supplémentaires laissent la place au nom du fichier et à la sélection complète en JSON compact lorsqu'on renvoie le CSV et son format avec le même encodage. Le texte CSV décodé reste limité à 1 Mio et à 5 000 enregistrements. Les erreurs de format et les réponses `404` suivent les mêmes règles que pour la prévisualisation. Le dépassement de la taille du corps ou du texte CSV retourne `413 payload_too_large`. Pour la sélection, le détail du Problem Details `422 validation_error` peut indiquer les codes suivants.

| Code | Pointeur | Règle |
|---|---|---|
| `invalid_file_name` | `#/fileName` | Le nom doit contenir de 1 à 255 caractères après suppression des espaces aux extrémités et ne doit contenir aucun caractère de contrôle. |
| `invalid_selection_size` | `#/rows` | Il faut sélectionner de 1 à 5 000 lignes. |
| `duplicate_csv_selection` | `#/rows/{index}/line` | Une ligne ne peut apparaître qu'une seule fois dans la sélection. |
| `csv_line_not_found` | `#/rows/{index}/line` | La ligne doit commencer un enregistrement de données. |
| `rejected_csv_line` | `#/rows/{index}/line` | L'enregistrement sélectionné doit être valide. |
| `invalid_value` | Champ concerné | Un champ de la sélection est absent ou invalide. |
