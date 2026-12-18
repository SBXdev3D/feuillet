// French: shared words and the PDF/A Archive dialog.
// Typography: a narrow no-break space (U+202F) before : ; ? ! and inside « ».
const fr: Record<string, string> = {
  Cancel: "Annuler",
  Done: "Terminé",
  "Checking…": "Vérification…",

  "PDF/A Archive": "Archive PDF/A",
  "PDF/A is the standard for keeping documents readable for decades: everything needed to show them is inside the file.":
    "PDF/A est la norme qui garde les documents lisibles pendant des décennies : tout ce qu’il faut pour les afficher est dans le fichier.",
  "This document meets PDF/A-2b.": "Ce document est conforme à PDF/A-2b.",
  "The file claims PDF/A-{part}, but it doesn't meet PDF/A-2b:":
    "Le fichier se dit PDF/A-{part}, mais il n’est pas conforme à PDF/A-2b :",
  "The file claims PDF/A-{part}, but it doesn't meet PDF/A-2b yet. Converting fixes this:":
    "Le fichier se dit PDF/A-{part}, mais il n’est pas encore conforme à PDF/A-2b. La conversion corrige ceci :",
  "This document doesn't meet PDF/A-2b:": "Ce document n’est pas conforme à PDF/A-2b :",
  "This document doesn't meet PDF/A-2b yet. Converting fixes this:":
    "Ce document n’est pas encore conforme à PDF/A-2b. La conversion corrige ceci :",
  "Feuillet can't fix the first problem, so it can't convert this document.":
    "Feuillet ne peut pas corriger le premier problème, il ne peut donc pas convertir ce document.",
  "Feuillet can't fix the first {n} problems, so it can't convert this document.":
    "Feuillet ne peut pas corriger les {n} premiers problèmes, il ne peut donc pas convertir ce document.",
  "Converting embeds fonts, adds the sRGB colour profile and the PDF/A label, and removes scripts, attachments and actions that launch or play things. The pages look the same.":
    "La conversion incorpore les polices, ajoute le profil colorimétrique sRGB et la mention PDF/A, et supprime les scripts, les pièces jointes et les actions qui lancent ou lisent quelque chose. Les pages restent identiques.",
  "Converting…": "Conversion…",
  "Convert to PDF/A": "Convertir en PDF/A",
  "Converted to PDF/A-2b. Save to keep it.": "Converti en PDF/A-2b. Enregistrez pour le conserver.",
  "the font {name} is not embedded": "la police {name} n’est pas incorporée",
  "the font {name} is not embedded, and no installed font can stand in for it":
    "la police {name} n’est pas incorporée, et aucune police installée ne peut la remplacer",
  "the document is password-protected; remove the password first":
    "le document est protégé par un mot de passe ; retirez d’abord le mot de passe",
  "the file is a PDF version newer than 1.7": "le fichier est dans une version de PDF plus récente que 1.7",
  "the file has no identifier": "le fichier n’a pas d’identifiant",
  "the metadata does not identify the file as PDF/A-2b": "les métadonnées n’identifient pas le fichier comme PDF/A-2b",
  "there is no output intent (colour profile) for the device colours used":
    "aucun profil de sortie (profil colorimétrique) ne couvre les couleurs utilisées",
  "CMYK colours are used without a CMYK output intent": "des couleurs CMJN sont utilisées sans profil de sortie CMJN",
  "the document contains JavaScript": "le document contient du JavaScript",
  "the document has actions PDF/A forbids, such as launching files or playing media":
    "le document contient des actions interdites par PDF/A, comme lancer des fichiers ou lire des médias",
  "the document has additional actions (on opening, closing or fields)":
    "le document contient des actions supplémentaires (à l’ouverture, à la fermeture ou sur des champs)",
  "the document has attached files": "le document contient des pièces jointes",
  "the document has media, 3D or file attachment annotations":
    "le document contient des annotations multimédia, 3D ou de pièce jointe",
  "some annotations are hidden or don't print": "certaines annotations sont masquées ou ne s’impriment pas",
  "some annotations have no appearance to show": "certaines annotations n’ont pas d’apparence à afficher",
  "the form includes an XFA form": "le formulaire contient un formulaire XFA",
  "the form asks readers to redraw its fields": "le formulaire demande aux lecteurs de redessiner ses champs",
  "some content is stored outside the file": "une partie du contenu est stockée hors du fichier",
  "some content uses LZW compression": "une partie du contenu utilise la compression LZW",
  "some images ask for smoothing or carry alternate versions":
    "certaines images demandent un lissage ou contiennent d’autres versions",
  "the document contains PostScript or references to other files' pages":
    "le document contient du PostScript ou des références à des pages d’autres fichiers",
  "some graphics states use transfer functions": "certains états graphiques utilisent des fonctions de transfert",
  "the layer settings lack names or switch layers automatically":
    "les réglages des calques n’ont pas de nom ou changent de calque automatiquement",
};
export default fr;
