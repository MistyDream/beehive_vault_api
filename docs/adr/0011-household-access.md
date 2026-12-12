# ADR-0011 — Authentifier la session et vérifier chaque accès au foyer

- Statut : Proposé
- Date : 2026-12-12

## Contexte et décisions existantes

[L’API locale](../api.md#foyers) retourne tous les foyers sans authentification. Le [produit](../product-foundation.md#utilisateur-initial) permet à une personne de gérer plusieurs foyers indépendants. Avant de concevoir la connexion, il faut savoir quelles données montrer après celle-ci et quand cesser de les montrer.

Deux décisions du client Web encadrent la proposition.

- Le [proxy Nuxt](https://github.com/MistyDream/beehive_vault_web/blob/a78a68a37f5e04f2bcc222096681537260c1ab25/docs/adr/0001-nuxt-server-api-proxy.md) expose `/api` sur la même origine. Il garde l’adresse de Rust et le préfixe `/v1` privés. Rust décide des accès et Nuxt transmet les [Problem Details](0007-rfc-9457-problem-details.md).
- Le [foyer actif](https://github.com/MistyDream/beehive_vault_web/blob/a78a68a37f5e04f2bcc222096681537260c1ab25/docs/active-household.md) est une préférence du navigateur. Le client la valide contre la liste avant de charger une page métier. Le choix d’un foyer ne prouve aucun droit.

### Décisions du propriétaire pour le MVP

- Chaque personne se connecte avec un identifiant et un mot de passe locaux. L’administrateur crée les comptes et réinitialise les mots de passe par commande d’administration.
- Une personne peut accéder à plusieurs foyers et plusieurs personnes peuvent partager un foyer avec des comptes distincts. Toutes les personnes rattachées ont les mêmes droits de lecture et d’écriture sur les données financières du foyer. Les invitations et les rôles sont reportés.
- Lors de la reprise des foyers existants, puis pour chaque ajout ou retrait manuel, le propriétaire de l’installation valide explicitement les rattachements et l’administrateur les applique localement.
- Toute personne connectée peut créer un foyer. Son rattachement est automatique dès la création, y compris si elle a déjà accès à un autre foyer.
- La connexion propose « Se souvenir de moi ». Le propriétaire retient pour l’instant deux durées configurables séparément et une échéance calculée à la connexion, sans prolongation à l’usage. Ces deux choix pourront être réexaminés.
- La déconnexion ferme uniquement la session courante. Une réinitialisation administrative du mot de passe révoque immédiatement toutes les sessions du compte, y compris celles avec mémorisation.

## Hypothèses de travail

Le premier client est le navigateur, avec une origine HTTPS connue et un canal privé protégé entre Nuxt et Rust. Aucun client mobile autonome n’est requis à ce stade.

## Recommandation

### Séparer identité, session et rattachement

L’identité représente une personne par un UUID stable, indépendant de son identifiant de connexion. Une session associe temporairement un navigateur à une seule identité. Une identité peut avoir plusieurs sessions et aucun foyer. Chaque couple (identité, foyer) dispose au plus d’un rattachement.

Rust retrouve l’identité à partir de la session et vérifie le rattachement courant à chaque opération. La session ne contient ni liste figée de droits ni foyer actif. Un retrait concerne toutes les sessions de la personne pour ce seul foyer. Il préserve les accès des autres personnes, les données communes et les autres foyers de la personne. Révoquer une session laisse intacts les rattachements et les autres sessions.

### Premier accès et reprise locale

1. Avant d’ouvrir l’accès Web, l’administrateur crée un compte local par personne via la commande d’administration et remet à chacun ses propres identifiants par un canal privé. Aucune inscription publique, aucun mot de passe par défaut. La première connexion suit le parcours ordinaire.
2. Sur une installation existante, inventorier et sauvegarder les foyers. Faire confirmer par le propriétaire chaque paire d’UUID (identité, foyer), y compris plusieurs paires pour un foyer partagé. Ne jamais attribuer les données au premier visiteur ni déduire un accès d’un nom ou du choix mémorisé.
3. L’administrateur applique les rattachements confirmés de façon atomique et réexécutable. Une paire déjà présente ne crée aucun doublon. Une référence inconnue interrompt la reprise pour correction locale. Conserver les foyers, leurs identifiants, écritures et références. Un foyer sans attribution confirmée reste inaccessible depuis le Web.
4. Sans foyer accessible, une identité connectée peut en créer un. L’API enregistre ensemble le foyer, ses catégories initiales et le rattachement au créateur issu de la session. Une création supplémentaire suit la même règle.

En cas de perte du mot de passe, l’administrateur le réinitialise par commande et transmet le nouveau mot de passe par un canal privé. La réinitialisation et la révocation de toutes les sessions du compte partagent une transaction pour couper aussi l’accès d’un appareil perdu. L’UUID et les rattachements restent inchangés.

### Comparaison des options de session

| Option | Intérêt derrière Nuxt | Coût ou limite |
|---|---|---|
| Session opaque gérée par Rust, cookie de même origine relayé par Nuxt | Une seule autorité pour la connexion, la révocation et les droits. Aucun jeton à gérer en JavaScript | Consultation serveur par requête et protection contre les requêtes intersites |
| Session gérée par Nuxt et jeton serveur vers Rust | Isole les jetons d’un éventuel fournisseur externe du navigateur | Deux cycles de vie à coordonner pour l’expiration et la déconnexion. Rust doit encore contrôler les foyers |
| Jeton signé autonome présenté à Rust | Vérification locale de la signature | Les droits embarqués peuvent devenir obsolètes. Une révocation immédiate exige de retrouver un état serveur. Exposer un jeton d’accès au script contredirait la frontière Web |

La première option permet de prendre en compte un retrait dès la requête suivante. Le coût d’une consultation de session par requête reste acceptable pour un usage personnel. Rust conserve en PostgreSQL une empreinte de la valeur aléatoire du cookie, l’identité, l’identifiant public du contexte de connexion, l’échéance et l’état de révocation. Le [contrat proposé](../client-contracts.md#authentification-et-accès-aux-foyers) précise le transport, les erreurs, les parcours et les tests.

Par défaut, le navigateur reçoit un cookie de session pour une durée ordinaire courte. « Se souvenir de moi » demande un cookie persistant et une durée plus longue. Le serveur fixe l’échéance à l’ouverture pour borner la validité même en cas d’utilisation continue. La déconnexion révoque la session courante, même mémorisée, et préserve les connexions sur les autres appareils.

### Conséquences

- Pour une lecture, vérifier les droits et sélectionner les données dans un même état cohérent. Pour une écriture, vérifier session et rattachement sous verrou dans la transaction PostgreSQL de l’opération. La révocation et le retrait prennent les verrous correspondants. Si le retrait passe en premier, l’écriture échoue entièrement. S’il passe après, il n’annule pas une écriture déjà validée.
- Un foyer inaccessible et un foyer absent produisent la même réponse. Le client recharge la liste pour retrouver un contexte utilisable. Les données déjà reçues ne peuvent pas être rappelées à distance. Le client doit les retirer dès qu’il constate la perte d’accès.
- Le passage à des sessions obligatoires demandera une mise en service coordonnée avec Nuxt et la reprise locale. Cette proposition ne rend pas l’API actuelle exposable publiquement.

## Valeurs à définir par le propriétaire avant implémentation

Seules les valeurs des durées ordinaire et persistante restent à fixer. Une durée courte limite l’accès résiduel sur un appareil partagé. Une durée persistante plus longue réduit les reconnexions sur un appareil personnel.

Ce document ne met en place aucun mécanisme, aucune migration, aucune invitation ni interface de gestion de membres.
