// French: dialogs. See app.ts for the conventions.
const fr: Record<string, string> = {
  // Shared by several dialogs
  Password: "Mot de passe",
  Untitled: "Sans titre",
  Pages: "Pages",
  "Page ranges": "Plages de pages",
  "All pages ({count})": "Toutes les pages ({count})",
  "Current page ({n})": "Page actuelle ({n})",
  Location: "Lieu",
  "file|Location": "Emplacement",
  "{size} MB": "{size} Mo",
  "{size} KB": "{size} Ko",
  "{n} page": "{n} page",
  "{n} pages": "{n} pages",

  // DigitalSignDialog
  "Digital ID": "Identifiant numérique",
  "Enter your name.": "Saisissez votre nom.",
  "Use a password of at least 6 characters.": "Utilisez un mot de passe d’au moins 6 caractères.",
  "The passwords don't match.": "Les mots de passe ne correspondent pas.",
  "Enter the digital ID's password.": "Saisissez le mot de passe de l’identifiant numérique.",
  "Choose another name: the signed copy can't replace the open file.":
    "Choisissez un autre nom : la copie signée ne peut pas remplacer le fichier ouvert.",
  "Signed as {name}. The signed copy is open in its own tab.":
    "Signé en tant que {name}. La copie signée est ouverte dans son propre onglet.",
  you: "vous",
  "Sign with Digital ID": "Signer avec un identifiant numérique",
  "A certificate signature shows who signed and proves the document hasn't changed since.":
    "Une signature par certificat indique qui a signé et prouve que le document n’a pas changé depuis.",
  "New digital ID": "Nouvel identifiant numérique",
  Name: "Nom",
  Email: "E-mail",
  "(optional)": "(facultatif)",
  "Confirm password": "Confirmer le mot de passe",
  "A self-signed ID: others see your signatures as valid once they choose to trust it. Keep the file and its password safe; anyone with both can sign as you.":
    "Un identifiant auto-signé : les autres voient vos signatures comme valides dès qu’ils choisissent de lui faire confiance. Conservez le fichier et son mot de passe en lieu sûr ; quiconque possède les deux peut signer à votre place.",
  "Self-signed": "Auto-signé",
  "Issued by {issuer}": "Émis par {issuer}",
  "valid until {date}": "valide jusqu’au {date}",
  "No digital ID chosen": "Aucun identifiant numérique choisi",
  "Choose…": "Choisir…",
  "Create…": "Créer…",
  Appearance: "Apparence",
  "Visible, bottom right of page {n}": "Visible, en bas à droite de la page {n}",
  "Visible, bottom left of page {n}": "Visible, en bas à gauche de la page {n}",
  "Visible, top right of page {n}": "Visible, en haut à droite de la page {n}",
  "Visible, top left of page {n}": "Visible, en haut à gauche de la page {n}",
  Invisible: "Invisible",
  Reason: "Motif",
  "I approve this document": "J’approuve ce document",
  "Signing saves a signed copy. Changes you save to it later are added after the signature, which stays valid.":
    "La signature enregistre une copie signée. Les modifications que vous y enregistrez ensuite sont ajoutées après la signature, qui reste valide.",
  Back: "Retour",
  "Creating…": "Création…",
  "Create and Save…": "Créer et enregistrer…",
  "Signing…": "Signature…",
  "Sign and Save…": "Signer et enregistrer…",

  // SignaturesBar
  someone: "quelqu’un",
  "A signature is invalid": "Une signature n’est pas valide",
  "{n} signatures are invalid": "{n} signatures ne sont pas valides",
  "Signed, but the signature can't be checked": "Signé, mais la signature ne peut pas être vérifiée",
  "Some signatures can't be checked": "Certaines signatures ne peuvent pas être vérifiées",
  "{name} and {count} others": "{name} et {count} autres",
  "{a} and {b}": "{a} et {b}",
  "Signed by {who}": "Signé par {who}",
  "Signed by {who} · changed since signing": "Signé par {who} · modifié depuis la signature",
  "Valid signature": "Signature valide",
  "Invalid signature": "Signature non valide",
  "Couldn't check this signature": "Impossible de vérifier cette signature",
  "Details…": "Détails…",
  Signatures: "Signatures",
  "Signed by": "Signé par",
  "an unknown signer": "un signataire inconnu",
  "self-signed": "auto-signé",
  "certificate from {issuer}": "certificat de {issuer}",
  "on {date}": "le {date}",
  "Reason: {reason}": "Motif : {reason}",
  "Location: {location}": "Lieu : {location}",
  "The document was changed after this signature. The signed version is intact; later changes aren't covered by it.":
    "Le document a été modifié après cette signature. La version signée est intacte ; les modifications ultérieures ne sont pas couvertes par celle-ci.",
  "The certificate wasn't valid at the signing time.": "Le certificat n’était pas valide au moment de la signature.",
  "Go to page {n}": "Aller à la page {n}",
  "Feuillet checks that the signed content is unchanged and that each signature matches its certificate. It doesn't check whether a certificate is trusted or has been revoked.":
    "Feuillet vérifie que le contenu signé n’a pas changé et que chaque signature correspond à son certificat. Il ne vérifie pas si un certificat est approuvé ou a été révoqué.",

  // SignatureDialog
  Images: "Images",
  "Nothing to save yet.": "Rien à enregistrer pour l’instant.",
  Signature: "Signature",
  "Your Signature": "Votre signature",
  "Kept on this computer and reused each time you sign. Placed signatures are images, not certified digital signatures.":
    "Conservée sur cet ordinateur et réutilisée à chaque signature. Les signatures placées sont des images, pas des signatures numériques certifiées.",
  How: "Méthode",
  "verb|Draw": "Dessiner",
  "verb|Type": "Saisir",
  Image: "Image",
  "Type your name": "Saisissez votre nom",
  "Your name": "Votre nom",
  Clear: "Effacer",
  "Chosen signature": "Signature choisie",
  "Choose Another…": "Choisir une autre…",
  "Choose Image…": "Choisir une image…",
  "Forget Saved Signature": "Oublier la signature enregistrée",
  Save: "Enregistrer",

  // PageMarksDialog ({page}, {pages}, {date}, {file}, {title} stay as typed)
  DRAFT: "BROUILLON",
  "Page numbers": "Numéros de page",
  "Page X of Y": "Page X sur Y",
  "File and date": "Fichier et date",
  "Page {page} of {pages}": "Page {page} sur {pages}",
  "Added to {n} page. Apply again to change them, or remove them from the same dialog.":
    "Ajouté à {n} page. Appliquez à nouveau pour les modifier, ou supprimez-les depuis la même fenêtre.",
  "Added to {n} pages. Apply again to change them, or remove them from the same dialog.":
    "Ajouté à {n} pages. Appliquez à nouveau pour les modifier, ou supprimez-les depuis la même fenêtre.",
  "Removed the headers, footers and watermarks Feuillet added.":
    "Les en-têtes, pieds de page et filigranes ajoutés par Feuillet ont été supprimés.",
  "No headers, footers or watermarks added by Feuillet were found.":
    "Aucun en-tête, pied de page ou filigrane ajouté par Feuillet n’a été trouvé.",
  "Headers, footers and watermark": "En-têtes, pieds de page et filigrane",
  "Headers, Footers & Watermark": "En-têtes, pieds de page et filigrane",
  Use: "Utilisez",
  or: "ou",
  "in the text.": "dans le texte.",
  Header: "En-tête",
  Footer: "Pied de page",
  Left: "Gauche",
  Centre: "Centre",
  Right: "Droite",
  "{band} left": "{band}, gauche",
  "{band} centre": "{band}, centre",
  "{band} right": "{band}, droite",
  Size: "Taille",
  Colour: "Couleur",
  Margin: "Marge",
  "Start at": "Commencer à",
  Watermark: "Filigrane",
  "Watermark text": "Texte du filigrane",
  Opacity: "Opacité",
  Angle: "Angle",
  "Behind the content": "Derrière le contenu",
  "All, or e.g. 2-10, 12": "Toutes, ou p. ex. 2-10, 12",
  "Remove Added Marks": "Supprimer les ajouts",
  Apply: "Appliquer",

  // PrintDialog
  "The pages opened in your PDF viewer: print from there.":
    "Les pages se sont ouvertes dans votre lecteur PDF : imprimez depuis celui-ci.",
  Print: "Imprimer",
  "Choose the pages here; the printer, copies and paper come next.":
    "Choisissez les pages ici ; l’imprimante, les copies et le papier viennent ensuite.",
  "Annotations, stamps and signatures": "Annotations, tampons et signatures",
  "Form field values always print; replies and hidden notes never do.":
    "Les valeurs des champs s’impriment toujours ; les réponses et les notes masquées jamais.",
  "Preparing…": "Préparation…",
  "Print…": "Imprimer…",

  // SplitDialog
  "{n} file": "{n} fichier",
  "{n} files": "{n} fichiers",
  "Choose a folder for the files": "Choisissez un dossier pour les fichiers",
  "Saved {n} file to {dir}.": "{n} fichier enregistré dans {dir}.",
  "Saved {n} files to {dir}.": "{n} fichiers enregistrés dans {dir}.",
  Split: "Diviser",
  "Split into Files": "Diviser en fichiers",
  "The open document does not change. Files are named after it, with their pages.":
    "Le document ouvert ne change pas. Les fichiers portent son nom, suivi de leurs pages.",
  Every: "Toutes les",
  pages: "pages",
  "Ranges, one file each:": "Plages, un fichier chacune :",
  "Choose Folder & Split": "Choisir un dossier et diviser",

  // CompressDialog
  "Compressed from {before} to {after} ({n} image made smaller). Save to keep it.":
    "Compressé de {before} à {after} ({n} image réduite). Enregistrez pour le conserver.",
  "Compressed from {before} to {after} ({n} images made smaller). Save to keep it.":
    "Compressé de {before} à {after} ({n} images réduites). Enregistrez pour le conserver.",
  "Nothing to make smaller at this level.": "Rien à réduire à ce niveau.",
  Compress: "Compresser",
  "Compressing…": "Compression…",
  "Images with more detail than their size on the page needs are made smaller. Drawings and text are not changed. Undo brings the originals back until you save.":
    "Les images plus détaillées que ne l’exige leur taille sur la page sont réduites. Les dessins et le texte ne changent pas. Annuler rétablit les originaux tant que vous n’avez pas enregistré.",
  Screen: "Écran",
  Standard: "Standard",
  "96 dpi images. Smallest; fine for reading on screen.": "Images à 96 ppp. Le plus léger ; convient à la lecture à l’écran.",
  "150 dpi images. Good on screen and for office printing.": "Images à 150 ppp. Bien à l’écran et pour l’impression au bureau.",
  "300 dpi images. For quality printing.": "Images à 300 ppp. Pour une impression de qualité.",

  // PasswordDialog
  "“{name}” is protected": "« {name} » est protégé",
  "Enter the password to open it.": "Saisissez le mot de passe pour l’ouvrir.",
  "That password is not correct.": "Ce mot de passe est incorrect.",
  Open: "Ouvrir",

  // DocumentInfo
  "Document info": "Propriétés du document",
  Title: "Titre",
  Author: "Auteur",
  Subject: "Sujet",
  Keywords: "Mots-clés",
  Created: "Créé",
  Modified: "Modifié",
  Application: "Application",
  "PDF producer": "Producteur PDF",
  "PDF version": "Version PDF",
  "Remove Hidden Data…": "Supprimer les données masquées…",

  // SanitizeDialog
  Metadata: "Métadonnées",
  "Title, author, dates, the apps used, private app data and page thumbnails.":
    "Titre, auteur, dates, applications utilisées, données privées des applications et vignettes des pages.",
  "Attached files": "Pièces jointes",
  "Files embedded in the document or attached to its pages.": "Fichiers incorporés au document ou joints à ses pages.",
  "Scripts and actions": "Scripts et actions",
  "JavaScript, and actions that open apps, send or import data. Links to web pages stay.":
    "JavaScript, et actions qui ouvrent des applications, envoient ou importent des données. Les liens vers des pages web restent.",
  "Hidden layers": "Calques masqués",
  "Content in layers that are turned off. Visible layers become ordinary content.":
    "Contenu des calques désactivés. Les calques visibles deviennent du contenu ordinaire.",
  "Removed {n} item of hidden data. Save to make it permanent.":
    "{n} élément de données masquées supprimé. Enregistrez pour rendre la suppression définitive.",
  "Removed {n} items of hidden data. Save to make it permanent.":
    "{n} éléments de données masquées supprimés. Enregistrez pour rendre la suppression définitive.",
  "Remove hidden data": "Supprimer les données masquées",
  "Remove Hidden Data": "Supprimer les données masquées",
  "What readers don't see but any PDF tool can find. Earlier versions of the document are never kept: Feuillet always saves the whole file afresh.":
    "Ce que les lecteurs ne voient pas mais que n’importe quel outil PDF peut trouver. Les versions antérieures du document ne sont jamais conservées : Feuillet réenregistre toujours le fichier en entier.",
  "Looking…": "Recherche…",
  None: "Aucun",
  "This document holds none of these.": "Ce document ne contient rien de tout cela.",
  Remove: "Supprimer",

  // OcrDialog
  "{n} page already had text and was left alone.": "{n} page avait déjà du texte et n’a pas été modifiée.",
  "{n} pages already had text and were left alone.": "{n} pages avaient déjà du texte et n’ont pas été modifiées.",
  "Recognized {words} words on {n} page.{skipped} Save to keep it.":
    "{words} mots reconnus sur {n} page.{skipped} Enregistrez pour le conserver.",
  "Recognized {words} words on {n} pages.{skipped} Save to keep it.":
    "{words} mots reconnus sur {n} pages.{skipped} Enregistrez pour le conserver.",
  "No text was found.{skipped}": "Aucun texte n’a été trouvé.{skipped}",
  "Recognize Text": "Reconnaître le texte",
  "Makes scanned pages searchable and lets you select and copy their text. The pages look the same.":
    "Rend les pages numérisées consultables et permet d’en sélectionner et copier le texte. Les pages restent identiques.",
  "Text recognition needs its models ({size}), downloaded once from Feuillet's releases on GitHub. They read the Latin alphabet: English, French, Spanish, German and the like.":
    "La reconnaissance de texte a besoin de ses modèles ({size}), téléchargés une seule fois depuis les versions de Feuillet sur GitHub. Ils lisent l’alphabet latin : anglais, français, espagnol, allemand, etc.",
  "The models come from the Ocrs project, trained on Google Research's HierText dataset, and are licensed CC BY-SA 4.0.":
    "Les modèles proviennent du projet Ocrs, entraînés sur le jeu de données HierText de Google Research, et sont sous licence CC BY-SA 4.0.",
  "Skip pages that already have text": "Ignorer les pages qui ont déjà du texte",
  "Pages that aren't scans keep their own text untouched.":
    "Les pages qui ne sont pas numérisées gardent leur propre texte intact.",
  "Downloading…": "Téléchargement…",
  "Downloading… {done} of {total}": "Téléchargement… {done} sur {total}",
  "Reading page {page} ({done} of {total})…": "Lecture de la page {page} ({done} sur {total})…",
  "Starting…": "Démarrage…",
  "Download {size}": "Télécharger {size}",
};
export default fr;
