# Modèle (contrat)

Fait observable : l’API renvoie un COP binaire (low/medium/high etc.), pas des floats.
Conséquence : si les seuils binaires sont mal choisis, l’UI peut “mentir” (aucun signal) alors que l’état réel dérive.

Couches : POL / SOC / LOG / MIL / INT  
Moyens : FORCE / CYBER / INFO / ECO / INST

Interdits (stabilité du modèle) :
- ajouter une couche sans en retirer une
- ajouter un moyen sans définir ses couples (means,layer) valides côté serveur

Corridor :
- un corridor est un lien logique entre nœuds qui permet diffusion/propagation (modèle A).
- ses attributs (capacity/risk/controllability) existent pour ouvrir l’évolution vers LOG, mais tant qu’ils ne sont pas utilisés, ils doivent être considérés comme “décoratifs” (risque de fausse profondeur).
