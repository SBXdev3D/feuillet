// French: shell (App, toolbar, sidebar, viewer, palette). See app.ts for the conventions.
const fr: Record<string, string> = {
  // App: command palette groups (shown in CommandPalette)
  File: "Fichier",
  Edit: "Édition",
  View: "Présentation",
  Pages: "Pages",
  Tabs: "Onglets",
  Go: "Aller",
  Tool: "Outil",
  "Open Recent": "Ouvrir un fichier récent",

  // App: toolbar tool groups (Toolbar)
  Markup: "Surlignage",
  Draw: "Dessin",
  "Sign & stamp": "Signer et tamponner",

  // App: commands
  "Open…": "Ouvrir…",
  "Next Tab": "Onglet suivant",
  "Previous Tab": "Onglet précédent",
  "Turn High Contrast Off": "Désactiver le contraste élevé",
  "Turn High Contrast On": "Activer le contraste élevé",
  "Show Side by Side": "Afficher côte à côte",
  "Hide Side by Side": "Masquer l’affichage côte à côte",
  "Save As…": "Enregistrer sous…",
  "Close Tab": "Fermer l’onglet",
  "Document Info": "Propriétés du document",
  "Remove Hidden Data…": "Supprimer les données masquées…",
  Undo: "Annuler",
  Redo: "Rétablir",
  "Find and Redact…": "Rechercher et caviarder…",
  "Redact by Removing Content": "Caviarder en supprimant le contenu",
  "Redact as Image": "Caviarder en image",
  "Zoom In": "Zoom avant",
  "Zoom Out": "Zoom arrière",
  "Actual Size": "Taille réelle",
  "Fit Width": "Ajuster à la largeur",
  "Fit Page": "Ajuster à la page",
  "Hide Sidebar": "Masquer la barre latérale",
  "Show Sidebar": "Afficher la barre latérale",
  "First Page": "Première page",
  "Last Page": "Dernière page",
  "Rotate Left": "Faire pivoter à gauche",
  "Rotate Right": "Faire pivoter à droite",
  "Insert Blank Page": "Insérer une page blanche",
  "Headers, Footers & Watermark…": "En-têtes, pieds de page et filigrane…",
  "Split into Files…": "Diviser en fichiers…",
  "Compress…": "Compresser…",
  "Print…": "Imprimer…",
  "Sign with Digital ID…": "Signer avec un identifiant numérique…",
  "Recognize Text (OCR)…": "Reconnaître le texte (OCR)…",
  "Compare Documents…": "Comparer des documents…",
  "PDF/A Archive…": "Archive PDF/A…",
  "Flatten Annotations…": "Aplatir les annotations…",
  "Insert Pages from PDF…": "Insérer des pages d’un PDF…",
  "Save Pages as PDF…": "Enregistrer des pages en PDF…",
  "Delete Pages": "Supprimer des pages",

  // App: flattening, banners, start screen, keyboard help
  "Annotations, stamps, signatures and form fields become part of the pages, as they print. They can no longer be moved, edited or filled in. Replies and hidden notes are removed. You can undo this until you close the document.":
    "Les annotations, tampons, signatures et champs de formulaire font désormais partie des pages, tels qu’ils s’impriment. Ils ne peuvent plus être déplacés, modifiés ni remplis. Les réponses et les notes masquées sont supprimées. Vous pouvez annuler cette opération jusqu’à la fermeture du document.",
  "Flatten Annotations?": "Aplatir les annotations ?",
  Flatten: "Aplatir",
  "Flattened {n} page. Save to keep it.": "{n} page aplatie. Enregistrez pour la conserver.",
  "Flattened {n} pages. Save to keep it.": "{n} pages aplaties. Enregistrez pour les conserver.",
  "There was nothing to flatten.": "Il n’y avait rien à aplatir.",
  Dismiss: "Fermer",
  "Drop a PDF here, or": "Déposez un PDF ici, ou",
  "Open a PDF…": "Ouvrir un PDF…",
  "Drop to open": "Déposez pour ouvrir",
  "Enter edits its text. Arrow keys move it, Shift with them moves further. Delete removes it.":
    "Entrée modifie son texte. Les flèches le déplacent, avec Maj plus loin. Supprimer l’efface.",
  "Enter edits text. Arrow keys move it, Shift with them moves further. Plus and minus resize an image. Delete removes it.":
    "Entrée modifie le texte. Les flèches le déplacent, avec Maj plus loin. Plus et moins redimensionnent une image. Supprimer l’efface.",

  // Toolbar
  "Toggle sidebar": "Afficher ou masquer la barre latérale",
  "Page number": "Numéro de page",
  "Zoom out": "Zoom arrière",
  Zoom: "Zoom",
  Automatic: "Automatique",
  "Fit width": "Ajuster à la largeur",
  "Fit page": "Ajuster à la page",
  "Zoom in": "Zoom avant",
  Tools: "Outils",
  "Document info": "Propriétés du document",
  Open: "Ouvrir",

  // ContextBar
  "Tool options": "Options de l’outil",
  "Markup style": "Style de surlignage",
  "Cover style": "Style de masquage",
  "Sign or stamp": "Signer ou tamponner",
  Shape: "Forme",
  Colour: "Couleur",
  Width: "Épaisseur",
  Size: "Taille",
  "Edit text": "Modifier le texte",
  Comment: "Commenter",
  "Made in another app: you can move, comment or delete it.":
    "Créée dans une autre app : vous pouvez la déplacer, la commenter ou la supprimer.",
  "Delete image": "Supprimer l’image",
  "Drag to move, drag the corner to resize.": "Faites glisser pour déplacer, faites glisser le coin pour redimensionner.",
  "Click text to change it (a paragraph opens as one block: ⌘/Ctrl+Enter applies), or empty space to add text. Drag images to move them.":
    "Cliquez sur du texte pour le modifier (un paragraphe s’ouvre d’un seul bloc : ⌘/Ctrl+Entrée valide), ou sur un espace vide pour ajouter du texte. Faites glisser les images pour les déplacer.",
  "Drag a box where the image goes, or click to place it.":
    "Tracez un cadre à l’emplacement de l’image, ou cliquez pour la placer.",
  "Turn the page into an image with the box burned in: removes everything under it, but the page's text is no longer selectable":
    "Transforme la page en image avec le cadre incrusté : supprime tout ce qui se trouve dessous, mais le texte de la page n’est plus sélectionnable",
  "As image": "En image",
  "Drag over what to remove. The page becomes an image with black boxes; its text is no longer selectable.":
    "Faites glisser sur ce qu’il faut supprimer. La page devient une image avec des cadres noirs ; son texte n’est plus sélectionnable.",
  "Drag over what to remove. Text, images, form fields and annotations under the box are deleted from the file; drawings and text inside pictures are covered.":
    "Faites glisser sur ce qu’il faut supprimer. Le texte, les images, les champs de formulaire et les annotations sous le cadre sont supprimés du fichier ; les dessins et le texte à l’intérieur des images sont recouverts.",
  "Drag to paint white over an area. What is underneath stays in the file: use Redact to remove it.":
    "Faites glisser pour peindre en blanc une zone. Ce qui se trouve dessous reste dans le fichier : utilisez Caviarder pour le supprimer.",
  "Drag a box over what should be clickable, then choose a page or web address. Click a link to change or delete it.":
    "Tracez un cadre sur ce qui doit être cliquable, puis choisissez une page ou une adresse web. Cliquez sur un lien pour le modifier ou le supprimer.",
  "Your signature": "Votre signature",
  "Change…": "Modifier…",
  "Create Signature…": "Créer une signature…",
  "Click to place it, or drag a box for its size. Drag it afterwards with Select to move it.":
    "Cliquez pour la placer, ou tracez un cadre pour choisir sa taille. Déplacez-la ensuite avec l’outil Sélection.",
  "Other…": "Autre…",
  "Stamp text": "Texte du tampon",
  "Click where it goes.": "Cliquez à l’emplacement voulu.",
  "Click on the page to place it.": "Cliquez sur la page pour le placer.",
  "Select text to mark it up.": "Sélectionnez du texte pour le surligner.",

  // Sidebar
  Sidebar: "Barre latérale",
  Thumbnails: "Vignettes",
  Outline: "Signets",
  Comments: "Commentaires",
  "Edit Bookmarks": "Modifier les signets",
  "This document has no outline.": "Ce document n’a pas de signets.",
  "Add Bookmarks…": "Ajouter des signets…",

  // TabBar
  "Open documents": "Documents ouverts",
  "Close {name}": "Fermer {name}",
  "Show another open document beside this one": "Afficher un autre document ouvert à côté de celui-ci",
  "Side by Side": "Côte à côte",

  // CommandPalette
  Commands: "Commandes",
  "Type a command…": "Saisissez une commande…",
  Command: "Commande",
  "No matching command": "Aucune commande correspondante",

  // RecentFiles
  "Recent files": "Fichiers récents",
  Recent: "Récents",
  Clear: "Effacer",
  "Remove {name} from the list": "Retirer {name} de la liste",
  "Remove from the list": "Retirer de la liste",

  // SearchBar
  "Search failed": "La recherche a échoué",
  "Searching…": "Recherche…",
  "No matches": "Aucun résultat",
  "Find in document": "Rechercher dans le document",
  Previous: "Précédent",
  "Previous match": "Résultat précédent",
  Next: "Suivant",
  "Next match": "Résultat suivant",
  "Close search": "Fermer la recherche",

  // Thumbnails
  "Page actions": "Actions sur les pages",
  "Rotate page left": "Faire pivoter la page à gauche",
  "Rotate {n} pages left": "Faire pivoter les {n} pages à gauche",
  "Rotate left": "Faire pivoter à gauche",
  "Rotate page right": "Faire pivoter la page à droite",
  "Rotate {n} pages right": "Faire pivoter les {n} pages à droite",
  "Rotate right": "Faire pivoter à droite",
  "Insert a blank page after the page": "Insérer une page blanche après la page",
  "Insert a blank page after the {n} pages": "Insérer une page blanche après les {n} pages",
  "Insert blank page": "Insérer une page blanche",
  "Insert pages from a PDF…": "Insérer des pages d’un PDF…",
  "Insert pages from a PDF": "Insérer des pages d’un PDF",
  "Save the page as a new PDF…": "Enregistrer la page dans un nouveau PDF…",
  "Save the {n} pages as a new PDF…": "Enregistrer les {n} pages dans un nouveau PDF…",
  "Extract pages": "Extraire des pages",
  "Delete the page": "Supprimer la page",
  "Delete the {n} pages": "Supprimer les {n} pages",
  "Delete pages": "Supprimer des pages",
  "Drag to reorder. {mod}-click or Shift-click to pick several.":
    "Faites glisser pour réorganiser. {mod}clic ou Maj-clic pour en choisir plusieurs.",

  // Viewer
  "Document pages": "Pages du document",

  // AnnotLayer, ContentLayer
  "Moved {n} point": "Déplacé de {n} point",
  "Moved {n} points": "Déplacé de {n} points",
  Smaller: "Plus petit",
  Larger: "Plus grand",
  "{font}, {size} pt": "{font}, {size} pt",
  "Image, {width} × {height} px": "Image, {width} × {height} px",
  Paragraph: "Paragraphe",
  "⌘/Ctrl+Enter to apply, Esc to cancel. Return starts a new line.":
    "⌘/Ctrl+Entrée pour valider, Échap pour annuler. Retour commence une nouvelle ligne.",

  // TextPromptBox
  "Text or comment": "Texte ou commentaire",
  "Type here": "Saisissez ici",
  "{keys} to finish · Esc to cancel": "{keys} pour terminer · Échap pour annuler",

  // Updates (updates.svelte.ts)
  "Check for Updates…": "Rechercher des mises à jour…",
  "Feuillet is up to date.": "Feuillet est à jour.",
  "Couldn't check for updates: {reason}": "Impossible de rechercher des mises à jour\u202f: {reason}",
  "Feuillet {version} is available.": "Feuillet {version} est disponible.",
  "Downloading Feuillet {version}…": "Téléchargement de Feuillet {version}…",
  "Downloading Feuillet {version}… {percent} %": "Téléchargement de Feuillet {version}… {percent}\u202f%",
  "Install and Restart": "Installer et redémarrer",
  Later: "Plus tard",
  "The update is installed. Restart Feuillet to use it.": "La mise à jour est installée. Redémarrez Feuillet pour l’utiliser.",
  Restart: "Redémarrer",
  "The update couldn't be installed: {reason}": "La mise à jour n’a pas pu être installée\u202f: {reason}",
  "Normal Pages": "Pages normales",
  "Dark Pages": "Pages sombres",
  "Sepia Pages": "Pages sépia",
  "Normal pages": "Pages normales",
  "Dark pages": "Pages sombres",
  "Sepia pages": "Pages sépia",
  Present: "Présenter",
  "Enter Full Screen": "Passer en plein écran",
  "Exit Full Screen": "Quitter le plein écran",
  Presentation: "Présentation",
  "Presenting. Arrow keys or space to move, Escape to stop.": "Présentation. Flèches ou espace pour avancer, Échap pour arrêter.",
  "Page {n} of {count}": "Page {n} sur {count}",
  "Single Page": "Page unique",
  "Two Pages": "Deux pages",
  "Two Pages, Cover Alone": "Deux pages, couverture seule",
};
export default fr;
