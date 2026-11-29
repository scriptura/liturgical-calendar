# ADR 004 — Support des Transferts Rétrogrades et Extension de la Canonicalization

**Statut :** Validé (Architecturalement acté en Spec v2.4.0)  
**Contexte :** La règle de 2008 pour la Solennité de Saint Joseph (19 mars) impose un transfert au samedi précédant le Dimanche des Rameaux si la collision a lieu durant la Semaine Sainte. Cela brise l'invariant de monotonie temporelle de la `TransferQueue` (qui traitait jusqu'ici des offsets positifs uniquement).

**Décisions :**

1. **Élargissement de l'Étape 3 (Canonicalization) :** Le pipeline de résolution des ancres passe de 6 à 7 étapes pour inclure la résolution des cibles `transfers.mobile`.
2. **Table `PreResolvedTransfers` :** Création d'une structure intermédiaire AOT. Si une fête définit un transfert mobile (ex: `pascha - 8`), sa cible est matérialisée dès l'étape de Canonicalization, avant même d'entrer dans l'algorithme de résolution des conflits.
3. **Dispatch de l'Étape 4 (Conflict Resolution) :** La Passe 3 (Éviction) est modifiée. Le moteur ne délègue plus systématiquement à la `TransferQueue` ; il interroge d'abord la table `PreResolvedTransfers`.

**Analyse CPU/Mémoire :**

- **Forge :** Augmentation marginale du temps de build (O(N) sur les transferts déclarés).
- **Engine :** Impact nul. La complexité est totalement absorbée en amont. Le binaire `.kald` résultant contient une position fixe déjà résolue.

**Contrat YAML (liturgical-scheme.md) :**

- Le bloc `transfers` devient strictement exclusif : `offset`, `date`, ou `mobile`.
- Introduction du type `mobile.offset` signé (`i32`) pour supporter les transferts rétrogrades.
