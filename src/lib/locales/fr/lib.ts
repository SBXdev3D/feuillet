// French: messages and labels made in src/lib (stores, editing, compare,
// comments export, accessibility descriptions) and the English label maps
// the components show through t().
const fr: Record<string, string> = {
  // Saving and opening (stores)
  Save: "Enregistrer",
  "Don't Save": "Ne pas enregistrer",
  "Unsaved changes": "Modifications non enregistrées",
  "Do you want to save the changes you made to {name}?":
    "Voulez-vous enregistrer les modifications apportées à {name} ?",
  "this document": "ce document",
  "the document": "le document",
  Untitled: "Sans titre",
  "Close a tab first: {max} documents can be open at once.":
    "Fermez d’abord un onglet : {max} documents peuvent être ouverts à la fois.",
  "Couldn't open {name}: {reason}": "Impossible d’ouvrir {name} : {reason}",
  "Couldn't save {name}: {reason}": "Impossible d’enregistrer {name} : {reason}",
  "Couldn't save to {name}: {reason}": "Impossible d’enregistrer dans {name} : {reason}",

  "This file was damaged. Feuillet repaired it and could read {n} page: save it to keep the repaired copy.":
    "Ce fichier était endommagé. Feuillet l’a réparé et a pu lire {n} page\u202f: enregistrez-le pour garder la copie réparée.",
  "This file was damaged. Feuillet repaired it and could read {n} pages: save it to keep the repaired copy.":
    "Ce fichier était endommagé. Feuillet l’a réparé et a pu lire {n} pages\u202f: enregistrez-le pour garder la copie réparée.",

  // Engine errors with values (api.ts detailedMessage)
  "page {page} does not exist (the document has {count} pages)": "la page {page} n’existe pas (le document a {count} pages)",
  "the text's font has no {chars}; replace the text in a system font instead":
    "la police du texte n’a pas {chars}\u202f; remplacez le texte par une police du système",
  "{n} character under the box is drawn in a way Feuillet cannot remove; nothing was redacted":
    "{n} caractère sous la zone est dessiné d’une façon que Feuillet ne peut pas supprimer\u202f; rien n’a été caviardé",
  "{n} characters under the box are drawn in a way Feuillet cannot remove; nothing was redacted":
    "{n} caractères sous la zone sont dessinés d’une façon que Feuillet ne peut pas supprimer\u202f; rien n’a été caviardé",
  "a form field under the box could not be removed; nothing was redacted":
    "un champ de formulaire sous la zone n’a pas pu être supprimé\u202f; rien n’a été caviardé",
  "some text under the box is drawn in a way Feuillet cannot remove":
    "du texte sous la zone est dessiné d’une façon que Feuillet ne peut pas supprimer",

  // Comments export file name
  Document: "Document",
  "{title} comments": "{title} commentaires",

  // Why a digital signature can't be checked (signing.rs)
  "signatures of type {format} cannot be checked": "les signatures de type {format} ne peuvent pas être vérifiées",
  "the signature has no byte range": "la signature n’a pas de plage d’octets",
  "the byte range is malformed": "la plage d’octets est mal formée",
  "the signed byte range does not match the file": "la plage d’octets signée ne correspond pas au fichier",
  "the signature value is malformed": "la valeur de la signature est mal formée",
  "the signature value is unreadable": "la valeur de la signature est illisible",
  "the signature value is not a CMS signature": "la valeur de la signature n’est pas une signature CMS",
  "the signature has no signer": "la signature n’a pas de signataire",
  "the signer's certificate is not in the signature": "le certificat du signataire n’est pas dans la signature",
  "the signature uses an unsupported digest algorithm": "la signature utilise un algorithme d’empreinte non pris en charge",
  "the signature has no message digest": "la signature n’a pas d’empreinte du message",
  "the document was changed after it was signed": "le document a été modifié après sa signature",
  "the signed attributes are unreadable": "les attributs signés sont illisibles",
  "unsupported digest algorithm": "algorithme d’empreinte non pris en charge",
  "the certificate's key is unreadable": "la clé du certificat est illisible",
  "the signature uses an unsupported algorithm": "la signature utilise un algorithme non pris en charge",
  "the certificate uses an unsupported curve": "le certificat utilise une courbe non prise en charge",
  "the certificate uses an unsupported key type": "le certificat utilise un type de clé non pris en charge",
  "the signature does not match the signer's certificate": "la signature ne correspond pas au certificat du signataire",

  // Engine errors with fixed wording
  "the PDF engine has stopped": "le moteur PDF s’est arrêté",
  "an engine job failed unexpectedly": "une tâche du moteur a échoué de façon inattendue",
  "this document needs a password": "ce document demande un mot de passe",
  "the password is not correct": "le mot de passe est incorrect",
  "this file is not a PDF or is too damaged to open": "ce fichier n’est pas un PDF ou il est trop endommagé pour être ouvert",

  // Pages
  "“{part}” is not a page or a range": "« {part} » n’est ni une page ni une plage",
  "“{part}” is outside pages 1–{count}": "« {part} » est hors des pages 1 à {count}",
  "no pages given": "aucune page indiquée",
  "Signed. The signed copy is open in its own tab.": "Signé. La copie signée est ouverte dans son propre onglet.",
  "A document needs at least one page.": "Un document doit avoir au moins une page.",
  "page {n}": "page {n}",
  "pages {from}-{to}": "pages {from} à {to}",
  "Couldn't extract the pages: {reason}": "Impossible d’extraire les pages : {reason}",
  "{paper} portrait": "{paper} portrait",
  "{paper} landscape": "{paper} paysage",

  // Page content and redaction
  Images: "Images",
  "Missing characters": "Caractères manquants",
  "some of these characters": "certains de ces caractères",
  "Replace Font": "Remplacer la police",
  "The font of this text has no {missing}.\n\nReplace the text in a system font instead? Its look may change.":
    "La police de ce texte n’a pas {missing}.\n\nRemplacer le texte par une police du système ? Son aspect peut changer.",
  "The font of this paragraph has no {missing}.\n\nRedraw the paragraph in a system font instead? Its look may change.":
    "La police de ce paragraphe n’a pas {missing}.\n\nRedessiner le paragraphe dans une police du système ? Son aspect peut changer.",
  "The paragraph now has {lines} lines, {n} more than before. Check it doesn't overlap what follows.":
    "Le paragraphe compte maintenant {lines} lignes, {n} de plus qu’avant. Vérifiez qu’il ne chevauche pas ce qui suit.",
  "Can't remove everything": "Impossible de tout supprimer",
  "Turn into Image": "Transformer en image",
  "{reason}.\n\nTurn this page into an image instead? The box is applied to the image, and text elsewhere on the page will no longer be selectable or searchable.":
    "{reason}.\n\nTransformer plutôt cette page en image ? La zone est appliquée à l’image, et le texte du reste de la page ne pourra plus être sélectionné ni recherché.",
  "{n} character": "{n} caractère",
  "{n} characters": "{n} caractères",
  "{n} image or drawing": "{n} image ou dessin",
  "{n} images or drawings": "{n} images ou dessins",
  "{n} annotation": "{n} annotation",
  "{n} annotations": "{n} annotations",
  "{n} form field with its value": "{n} champ de formulaire avec sa valeur",
  "{n} form fields with their values": "{n} champs de formulaire avec leurs valeurs",
  "Redacted: the page is now an image, with the box burned in. Its text is no longer selectable.":
    "Caviardé : la page est maintenant une image, avec la zone incrustée. Son texte ne peut plus être sélectionné.",
  "Redacted: removed {list}.": "Caviardé : {list} supprimé(s).",
  "Redacted: nothing to remove under the box.": "Caviardé : rien à supprimer sous la zone.",
  "Also removed {list}.": "Également supprimé(s) : {list}.",
  '{n} image reaches outside the box and is only covered: turn on "As image" to remove it.':
    "{n} image dépasse de la zone et n’est que masquée : activez « En image » pour la supprimer.",
  '{n} images reach outside the box and are only covered: turn on "As image" to remove them.':
    "{n} images dépassent de la zone et ne sont que masquées : activez « En image » pour les supprimer.",
  "Save to make it permanent.": "Enregistrez pour le rendre définitif.",

  // Links
  "This link opens something Feuillet doesn't follow, such as another file.":
    "Ce lien ouvre quelque chose que Feuillet ne suit pas, comme un autre fichier.",
  "Go to page {page}": "Aller à la page {page}",
  "Opens something else (not followed)": "Ouvre autre chose (non suivi)",

  // Compare
  "“{old}” became “{new}”": "« {old} » est devenu « {new} »",
  "Removed “{text}” on page {page}": "« {text} » supprimé, page {page}",
  "Added “{text}” on page {page}": "« {text} » ajouté, page {page}",
  "page {page} looks different in one place": "la page {page} diffère à un endroit",
  "page {page} looks different in {n} places": "la page {page} diffère à {n} endroits",
  "Page {page} was added": "La page {page} a été ajoutée",
  "Page {page} was removed": "La page {page} a été supprimée",

  // Comments export
  "# Comments: {title}": "# Commentaires : {title}",
  "## Page {page}": "## Page {page}",
  "No comments.": "Aucun commentaire.",
  "noun|Reply": "Réponse",
  Page: "Page",
  Thread: "Fil",
  Author: "Auteur",
  Date: "Date",
  Text: "Texte",
  yes: "oui",
  no: "non",

  // Accessibility descriptions
  "{kind} by {author}": "{kind} de {author}",
  "{label}: {text}": "{label} : {text}",
  "Image, {w} by {h} pixels": "Image, {w} sur {h} pixels",
  Image: "Image",
  "Text: {text}": "Texte : {text}",
  "{size} point": "{size} points",
  "High contrast on": "Contraste élevé activé",
  "High contrast off": "Contraste élevé désactivé",
  Yellow: "Jaune",
  Orange: "Orange",
  Red: "Rouge",
  Green: "Vert",
  Blue: "Bleu",
  Purple: "Violet",
  Black: "Noir",

  // Kinds of annotation (format.ts, a11y.svelte.ts)
  Highlight: "Surlignage",
  Underline: "Soulignement",
  "Strike-out": "Barré",
  Strikethrough: "Barré",
  Squiggly: "Ondulé",
  "Squiggly underline": "Soulignement ondulé",
  Note: "Note",
  "Text box": "Zone de texte",
  Drawing: "Dessin",
  Shape: "Forme",
  Rectangle: "Rectangle",
  Ellipse: "Ellipse",
  Arrow: "Flèche",
  Line: "Ligne",
  Stamp: "Tampon",
  Signature: "Signature",
  Annotation: "Annotation",

  // Tools (editor.svelte.ts)
  Select: "Sélection",
  "Strike out": "Barrer",
  Freehand: "Main levée",
  "Edit content": "Modifier le contenu",
  Redact: "Caviarder",
  "White out": "Masquer en blanc",
  "Form fields": "Champs de formulaire",
  Link: "Lien",

  // Stamps: shown in the list and written into the page
  Approved: "Approuvé",
  Draft: "Brouillon",
  Confidential: "Confidentiel",
  Rejected: "Rejeté",
  Final: "Définitif",

  // Find and Redact kinds (finder.svelte.ts)
  "Email addresses": "Adresses e-mail",
  "Phone numbers": "Numéros de téléphone",
  "Card numbers": "Numéros de carte",
  IBANs: "IBAN",
};
export default fr;
