### Post-mortem — Pourquoi le classement par pays était une impasse et comment l'architecture a été corrigée

#### 1. Pourquoi le modèle par pays (`nationalia/` / ISO) était une impasse

Dans un moteur *Data over Logic* compilé en AOT, le découpage territorial doit refléter l'autorité métier réelle (le droit liturgique / *Universal Norms on the Liturgical Year and the Calendar*), et non des découpages administratifs ou géographiques qui créent des cas limites structurels :

* **Absence de correspondance 1-pour-1 entre États et autorités liturgiques** : en droit liturgique, les calendriers propres nationaux ou régionaux relèvent des Conférences épiscopales (ou assemblées compétentes), pas des États-nations ni des codes pays ISO.
* **Cas limites géographiques et politiques** : les codes pays échouent sur des réalités comme l'Irlande unifiée, la Grande-Bretagne divisée entre plusieurs juridictions, ou les territoires d'outre-mer rattachés à des conférences épiscopales régionales distinctes.
* **Biais hiérarchique et diocèses transfrontaliers** : ancrer l'identité d'un diocèse sur un pays ou un préfixe national introduit un couplage artificiel qui ne correspond pas à la nature canonique des sièges ni aux réalités transfrontalières.
* **Faux scope continental** : l'absence de conférence épiscopale législative unifiée à l'échelle européenne rendait ambigu un scope continental autonome pour les patrons d'Europe.

#### 2. Résolution : juridictions canoniques et structure plate

La modélisation a été alignée sur l'*Ubiquitous Language* latin et sur les juridictions canoniques réelles :

* **Scopes canoniques explicites** : remplacement des notions de pays/régions administratives par des répertoires alignés sur la réalité canonique — `universale/`, `conferentiae/<ID>/`, `dioecesanae/<ID>/` et `ordines/` (en plus de `universale/` et `ordines/` déjà en place).
* **Nomenclature latine normalisée** : identifiants en latin normalisé en `snake_case` pour le système de fichiers, et forme curiale abrégée dans les labels latins (ex. `Lugdunen.`, `Parisien.`), avec conservation des formes au génitif (ex. `Sancti Stephani`).
* **Structure plate** : les scopes de même nature résident à plat sous leur répertoire parent (sans arborescence imbriquée par pays, région civile ou province ecclésiastique), la résolution et la priorité de fusion (*last-write-wins*) étant portées par l'ordre d'ingestion déterministe de la Forge et le verrouillage des identifiants.
* **Traitement des patrons d'Europe** : pas de scope continental autonome produisant un artefact séparé ; les promotions au rang de *Fête* sont portées directement dans les conférences concernées (ou factorisées en amont dans la Forge).

#### 3. Invariant retenu

Le système de fichiers ne encode plus une géographie politique approximative : il projette directement les périmètres normatifs canoniques dans un layout plat, déterministe et vérifiable à la compilation AOT.

---

Document rédigé le 29 novembre 2026.
