# ADR-0010 — Reconstruire le patrimoine du foyer à une date donnée

- Statut : Proposé
- Date : 2026-12-12

## Contexte

L’étape 4.1 de la [feuille de route](../roadmap.md) prévoit de montrer l’évolution du patrimoine. Le [résumé disponible](../api.md#patrimoine) consolide les soldes calculés des comptes actifs aujourd’hui. Pour reconstruire une journée passée, il faut retrouver le rapprochement applicable à cette date et savoir si chaque compte peut être valorisé.

Le [contrat futur](../client-contracts.md#patrimoine-historique) décrit une proposition. Les arbitrages ci-dessous restent ouverts avant toute implémentation.

## Règle proposée

### Solde de fin de journée

On utilise un même état cohérent des données du foyer pour toute la série. Pour chaque date civile `D` dans le fuseau du foyer et chaque compte, appliquer les règles de [rapprochement](0003-reconciliation-balance-snapshots.md) et de [comptabilisation](0005-model-financial-transactions.md) suivantes.

1. Retenir le dernier rapprochement de date `R ≤ D`, solde initial compris, quelle que soit sa source. Il peut précéder le début de la requête.
2. À son montant, ajouter les montants bruts signés (`accountAmount`) des écritures manuelles et importées non supprimées telles que `R < bookingDate ≤ D`. Le rapprochement couvre sa journée entière. Sans mouvement ultérieur, son montant reste inchangé.
3. Pour chaque transfert, appliquer chaque mouvement une seule fois à son propre compte, avec sa propre date et son propre rapprochement. La date source utilisée pour classer les opérations ne déplace pas la destination. Les deux effets économiques s’annulent quand les deux mouvements sont comptabilisés. Entre les deux dates, le net peut varier temporairement. Aucun compte de transit fictif ni flux de revenu ou de dépense n’est créé.

### Consolidation

Pour chaque solde brut connu, la valeur économique `E` est son opposé pour `credit_card`, `loan` et `other_liability`, et le solde lui-même pour les actifs. Comme dans le résumé actuel, le **signe de E** détermine ensuite le total auquel le compte contribue. Tous les calculs sont décimaux exacts, dans la devise du foyer.

```text
assets      = Σ max(E, 0)
liabilities = Σ max(-E, 0)
netWorth    = assets - liabilities
```

Pour `investment`, l’[ADR-0003](0003-reconciliation-balance-snapshots.md) retient la dernière valorisation manuelle en l’absence de positions. Aujourd’hui, `calculatedBalance` ajoute aussi les mouvements postérieurs pour ce type de compte. On propose de suivre ce **solde comptable** dans la série pour préserver la neutralité des versements et retraits. Seule une nouvelle valorisation peut constater une variation de marché. Aucun cours ni rendement n’est déduit des mouvements. Ce choix reste à valider.

### Couverture et cycle de vie

Le modèle ne conserve ni date d’ouverture bancaire ni historique des périodes d’archivage. La date de saisie d’un compte peut être postérieure à ses premiers relevés. On propose donc de considérer tous les comptes du foyer à chaque date, avec leur type actuel.

- Si aucun rapprochement ne précède `D` ou ne tombe ce jour-là, le solde est **inconnu**, même si des écritures existent. Partir de zéro ou remonter depuis un relevé ultérieur supposerait un historique exhaustif. Un seul solde inconnu rend les trois totaux du jour inconnus. L’ajout d’un compte peut donc rendre d’anciens points incomplets. Pour un foyer sans compte, les trois totaux valent zéro.
- Un historique partiel avant `R` suffit grâce au rapprochement. Après `R`, seules les écritures disponibles sont prises en compte. Le modèle ne permet pas de détecter un relevé manquant. Une série complète garantit que chaque point demandé est calculable, sans certifier l’exhaustivité des saisies.
- L’archivage exige un solde courant nul. Il conserve les valeurs antérieures et ne crée aucune écriture. La restauration efface `archivedAt` et reprend le même compte sans réinitialiser son solde. Par exemple, un compte à 80 EUR le 1er, soldé par une dépense de 80 le 2, puis archivé et restauré, conserve 80 le 1er et 0 le 2.

### Corrections rétroactives

Chaque lecture reconstruit le passé avec les informations corrigées disponibles au moment de la requête. Le modèle ne permet pas de rejouer ce que l’utilisateur voyait autrefois.

- Une saisie tardive, un import ou une correction de montant peut modifier les points à partir de la date de comptabilisation, jusqu’au premier rapprochement à cette date ou après, exclu. Une écriture du jour du rapprochement ne change donc aucun solde. Si une date ou un compte change, retirer l’ancien effet et appliquer le nouveau dans leurs intervalles respectifs.
- Une suppression logique exclut l’écriture de tous les points, même antérieurs à la suppression. Pour un transfert supprimé, exclure ses deux mouvements. Les rapprochements enregistrés conservent leurs montants.
- Corriger le montant ou la date d’un rapprochement impose de sélectionner à nouveau l’ancrage à chaque date concernée. Déplacer le premier peut changer la période de couverture.

À données identiques, le point d’aujourd’hui rejoint le résumé si chaque compte a un ancrage et si les comptes archivés ont toujours un solde nul. Une correction rétroactive qui laisse un solde non nul sur un compte archivé peut créer un écart, car le résumé exclut les comptes archivés.

## Exemples de contrôle

### Remboursement de prêt sur deux jours

Un foyer en EUR possède uniquement un compte courant et un prêt. Le 1er août 2026, les 1 000 EUR rapprochés sur le courant incluent déjà une dépense de 50 EUR du jour. Le premier solde connu du prêt date du 2. Un transfert de 100 EUR part du courant le 3 et réduit le capital dû le 4.

| Fin de journée | Événement | Courant brut | Prêt brut | Actifs | Dettes | Net |
|---|---|---:|---:|---:|---:|---:|
| 01/08 | Rapprochement du courant | 1 000 | inconnu | — | — | — |
| 02/08 | Rapprochement du prêt | 1 000 | 300 | 1 000 | 300 | 700 |
| 03/08 | Source −100 | 900 | 300 | 900 | 300 | 600 |
| 04/08 | Destination −100 | 900 | 200 | 900 | 200 | 700 |
| 05/08 | Dépense de 20 sur le prêt | 900 | 220 | 900 | 220 | 680 |
| 06/08 | Nouveau rapprochement du prêt | 900 | 215 | 900 | 215 | 685 |

Si la dépense du 5 passe de 20 à 10, le net du 5 devient 690. Sa suppression le ramène à 700. Dans les deux cas, le 6 reste à 685. Si on déplace ensuite le rapprochement du 6 au 7, le net du 6 redevient 700.

Autre contrôle des signes, avec seulement un découvert de 40 et une carte créditrice de 15. Les soldes bruts valent −40 et −15, donc les actifs valent 15, les dettes 40 et le net −25.

### Versement sur un investissement

Un autre foyer détient 500 EUR sur le courant et une valorisation manuelle de 2 000 EUR sur un compte d’investissement. Le lendemain, un transfert de 100 EUR comptabilisé des deux côtés donne 400 + 2 100 = 2 500 EUR. Figer la valorisation à 2 000 donnerait 2 400 EUR. Un nouveau rapprochement de 2 120 EUR le surlendemain porte le net à 2 520 EUR. Le versement est déjà inclus et l’écart de 20 EUR ne crée aucun revenu.

### Comparaison au résumé actuel

Dans le [jeu de démonstration](../demo-data.md) avant import CSV, le 30 octobre 2026 donne 3 945 + 3 500 + 3 000 − 9 700 = 745 EUR. Le rapprochement de l’investissement le 31 porte les actifs à 10 745 EUR. Le prêt rapproché à 9 700 EUR inclut déjà le remboursement de 100 EUR du 20. Sans autre écriture, on retrouve les **1 045 EUR** de patrimoine net du résumé actuel.

## Décisions ouvertes

Avant de déclarer le contrat prêt à implémenter, faire valider les points suivants et consigner les réponses dans cet ADR et le contrat.

1. Faut-il conserver tous les comptes, même archivés, et masquer les trois totaux dès qu’un ancrage manque, ou recueillir des dates d’ouverture et de clôture pour limiter le périmètre ?
2. Pour les investissements, faut-il retenir le solde comptable proposé ou figer la dernière valorisation manuelle selon l’ADR-0003, avec l’écart illustré ci-dessus ?
3. Accepte-t-on la variation temporaire entre les deux dates d’un transfert ou faut-il modéliser les fonds en transit ?
4. Les deux granularités et les plafonds proposés de 366 points journaliers ou 120 points mensuels couvrent-ils les besoins du tableau de bord ?
