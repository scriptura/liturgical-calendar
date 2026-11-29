# ADR 006 — Layout Binaire et Projection Vespérale (Vêpres I et Vigiles)

**Statut :** Validé (Architecturalement acté en Spec v2.4.0 et Scheme v1.5.0)  
**Contexte :** Le jour liturgique des Dimanches et des Solennités commence la veille au soir (Premières Vêpres / Messe de Vigile). L'Engine étant un projecteur de mémoire basé strictement sur le jour civil (DOY 0-based), il fallait exposer cette anticipation sans briser l'accès O(1) ni complexifier la logique de l'Engine.

**Décisions :**

1. **Rejet de l'indirection via le Secondary Pool (Approche $2 \times O(1)$) :**
   Les données du lendemain (ID, couleur) ne sont _pas_ dupliquées dans le Secondary Pool du jour courant. L'ajout de ces informations aurait dénaturé la sémantique du pool (réservé aux commémorations du jour) et forcé un saut mémoire inutile.
   L'architecture opte pour deux lectures séquentielles : si l'interface client détecte un signal vespéral sur `kal_read_entry(doy)`, elle effectue immédiatement un `kal_read_entry(doy+1)` pour obtenir les détails. Les slots étant contigus (8 bytes), cette seconde lecture frappe directement le cache L1.

2. **Exploitation des bits comme signaux de transition :**
   Les deux bits de poids fort de `CalendarEntry.flags` (jusqu'ici réservés) sont assignés à la signalisation AOT (Ahead-of-Time) :
   - **Bit 14 (`HAS_VESPERAE_I`) :** Indique que la liturgie des heures bascule ce soir-là sur l'office de la fête du lendemain.
   - **Bit 15 (`HAS_VIGILIA`) :** Double sémantique. Placé sur DOY, il indique qu'une messe de vigile doit être célébrée le soir même. Placé sur DOY+1 (la fête elle-même), il signale que cette solennité possède un formulaire de vigile propre. La combinaison du bit 14 permet au client de désambiguïser la source et la cible.

3. **Passe de Lookahead (Étape 5 - Materialization) :**
   La logique de projection est encapsulée dans une passe finale linéaire O(N) lors de la construction du `.kald`. La Forge analyse `DOY+1` : s'il s'agit d'une Solennité, d'un Dimanche, ou s'il porte le marqueur de vigile, elle rétro-projette les bits 14 ou 15 sur `DOY`. L'Engine ne fait aucun calcul d'anticipation.

**Analyse CPU/Mémoire :**

- **Forge :** Passe O(N) triviale sur 366 éléments (par an). Coût temporel nul.
- **Engine :** Zéro branchement interne. Structure `CalendarEntry` maintenue à 8 octets sans padding supplémentaire. Data Locality maximale.
- **Taille du binaire :** Impact strictement nul (0 octet ajouté). L'information est encodée dans l'espace binaire déjà alloué.

**Contrat YAML (liturgical-scheme.md) :**

- **Implicite par défaut :** La règle canonique (Solennité = Vêpres I) est gérée mathématiquement par la Forge. Aucun changement dans le YAML pour la majorité des fêtes.
- **Extension V-Vigilia :** Ajout du paramètre optionnel `has_vigil_mass: true` dans le bloc `history[]`.
- **Invariant canonique (GNLYC §73) :** Une validation (V-Vigilia) est ajoutée au Groupe D pour s'assurer que ce marqueur n'est autorisé que si la `nature` de la fête est une `sollemnitas`.
