# ADR-0011 — Authentifier la session et vérifier chaque accès au foyer

- Statut : Proposé
- Date : 2026-12-12

## Contexte et décisions existantes

[L’API locale](../api.md#foyers) retourne tous les foyers sans authentification. Le [produit](../product-foundation.md#utilisateur-initial) permet à une personne de gérer plusieurs foyers indépendants. Avant de concevoir la connexion, il faut savoir quelles données montrer après celle-ci et quand cesser de les montrer.

Deux décisions du client Web encadrent la proposition.

- Le [proxy Nuxt](https://github.com/MistyDream/beehive_vault_web/blob/a78a68a37f5e04f2bcc222096681537260c1ab25/docs/adr/0001-nuxt-server-api-proxy.md) expose `/api` sur la même origine. Il garde l’adresse de Rust et le préfixe `/v1` privés. Rust décide des accès et Nuxt transmet les [Problem Details](0007-rfc-9457-problem-details.md).
- Le [foyer actif](https://github.com/MistyDream/beehive_vault_web/blob/a78a68a37f5e04f2bcc222096681537260c1ab25/docs/active-household.md) est une préférence du navigateur. Le client la valide contre la liste avant de charger une page métier. Le choix d’un foyer ne prouve aucun droit.

## Hypothèses de travail

Le premier client est le navigateur, avec une origine HTTPS connue et un canal privé protégé entre Nuxt et Rust. Le propriétaire de l’installation peut intervenir localement avant la première connexion et identifier le destinataire de chaque foyer existant. Aucun fournisseur d’identité externe ni client mobile autonome n’est requis à ce stade.

## Recommandation

### Séparer identité, session et rattachement

L’identité représente une personne par un identifiant stable, indépendant de son nom de connexion. Une session associe temporairement un navigateur à une seule identité. Une identité peut avoir plusieurs sessions et accéder à zéro, un ou plusieurs foyers. Un rattachement explicite entre identité et foyer donne accès en lecture et en écriture. Pour le périmètre personnel, proposer une seule identité par foyer, sans rôles ni partage.

Rust retrouve l’identité à partir de la session et vérifie le rattachement courant à chaque opération. La session ne contient ni liste figée de droits ni foyer actif. Ainsi, retirer un rattachement touche toutes les sessions de la personne pour ce seul foyer. Révoquer une session laisse intacts les rattachements et les autres sessions.

### Premier accès et reprise locale

1. Avant d’ouvrir l’accès Web, l’administrateur prépare localement la première identité et lui remet ses identifiants par un canal privé. Aucune inscription publique, aucun mot de passe par défaut. La première connexion suit le parcours ordinaire.
2. Sur une installation existante, inventorier et sauvegarder les foyers. Faire confirmer par le propriétaire la correspondance explicite entre chaque UUID de foyer et l’identité à rattacher. Ne jamais attribuer les données au premier visiteur ni déduire le propriétaire d’un nom ou du choix mémorisé.
3. Appliquer les rattachements confirmés de façon atomique et réexécutable, sans recréer les foyers ni changer leurs identifiants, écritures ou références. En cas de conflit, interrompre la reprise et demander une correction locale. Un foyer sans attribution confirmée reste conservé et inaccessible depuis le Web.
4. Sans foyer accessible, une identité connectée peut en créer un. L’API enregistre ensemble le foyer, ses catégories initiales et le rattachement au créateur issu de la session. Une création supplémentaire suit la même règle.

### Comparaison des options de session

| Option | Intérêt derrière Nuxt | Coût ou limite |
|---|---|---|
| Session opaque gérée par Rust, cookie de même origine relayé par Nuxt | Une seule autorité pour la connexion, la révocation et les droits. Aucun jeton à gérer en JavaScript | Consultation serveur par requête et protection contre les requêtes intersites |
| Session gérée par Nuxt et jeton serveur vers Rust | Isole les jetons d’un éventuel fournisseur externe du navigateur | Deux cycles de vie à coordonner pour l’expiration et la déconnexion. Rust doit encore contrôler les foyers |
| Jeton signé autonome présenté à Rust | Vérification locale de la signature | Les droits embarqués peuvent devenir obsolètes. Une révocation immédiate exige de retrouver un état serveur. Exposer un jeton d’accès au script contredirait la frontière Web |

La première option permet de prendre en compte un retrait dès la requête suivante. Le coût d’une consultation de session par requête reste acceptable pour un usage personnel. Rust conserve en PostgreSQL une empreinte de la valeur aléatoire du cookie, l’identité, l’identifiant public du contexte de connexion, l’échéance et l’état de révocation. Le [contrat proposé](../client-contracts.md#authentification-et-accès-aux-foyers) précise le transport, les erreurs, les parcours et les tests.

### Conséquences

- Pour une lecture, vérifier les droits et sélectionner les données dans un même état cohérent. Pour une écriture, vérifier session et rattachement sous verrou dans la transaction PostgreSQL de l’opération. La révocation et le retrait prennent les verrous correspondants. Si le retrait passe en premier, l’écriture échoue entièrement. S’il passe après, il n’annule pas une écriture déjà validée.
- Un foyer inaccessible et un foyer absent produisent la même réponse. Le client recharge la liste pour retrouver un contexte utilisable. Les données déjà reçues ne peuvent pas être rappelées à distance. Le client doit les retirer dès qu’il constate la perte d’accès.
- Le passage à des sessions obligatoires demandera une mise en service coordonnée avec Nuxt et la reprise locale. Cette proposition ne rend pas l’API actuelle exposable publiquement.

## Arbitrages du propriétaire avant implémentation

- Confirmer l’amorçage local par identifiant et mot de passe, le responsable de la reprise et la procédure de récupération d’un accès perdu, ou choisir un fournisseur externe.
- Valider les attributions avant la bascule, l’accès exclusif en lecture et écriture et la création de foyers par toute identité connectée.
- Valider la durée fixe proposée de huit heures, sans prolongation automatique, et la déconnexion limitée à la session courante.

Ce document ne met en place aucun mécanisme, aucune migration, aucune invitation ni interface de gestion de membres.
