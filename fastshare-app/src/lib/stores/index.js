//! Barrel export de tous les stores.
//!
//! Permet d'importer plusieurs stores en une ligne :
//! ```js
//! import { moi, compteCharge, pairs, pairActif } from "$lib/stores/index.js";
//! ```
//!
//! Sans barrel, il faudrait :
//! ```js
//! import { moi, compteCharge } from "$lib/stores/auth.js";
//! import { pairs, pairActif } from "$lib/stores/pairs.js";
//! ```

// ════════════════════════════════════════════════════════════
// Auth
// ════════════════════════════════════════════════════════════
export {
  moi,
  compteCharge,
  chargerCompte,
  creerCompte,
  restaurerCompte,
  deconnecter,
  estConnecte,
} from "./auth.js";

// ════════════════════════════════════════════════════════════
// UI
// ════════════════════════════════════════════════════════════
export {
  vueActive,
  sidebarOuverte,
  toasts,
  toast,
  searchQuery,
  APP_VERSION,
  CORE_VERSION,
  ouvrirSidebar,
  fermerSidebar,
  toggleSidebar,
} from "./ui.js";

// Notifications
export {
  notifs,
  notifsUnread,
  pushNotif,
  markNotifRead,
  markAllNotifsRead,
  clearNotifs,
} from "./ui.js";

// ════════════════════════════════════════════════════════════
// Comptes
// ════════════════════════════════════════════════════════════
export {
  comptes,
  compteSelectionne,
  chargementComptes,
  erreurComptes,
  rafraichirComptes,
  selectionnerCompte,
  deselectionnerCompte,
  viderComptes,
} from "./comptes.js";

// ════════════════════════════════════════════════════════════
// Paires
// ════════════════════════════════════════════════════════════
export {
  pairs,
  pairActif,
  unreadCounts,
  pairsConnectes,
  pairExpanded,
  nbConnectes,
  nbNonLus,
  setPairEtat,
  upsertPair,
  mergePairs,
  trouverPair,
  incrementerNonLus,
  resetNonLus,
  viderPairs,
  // ⚡ Reconnexion automatique
  reconnexionsEnCours,
  marquerReconnexion,
  finReconnexion,
  tentativeReconnexion,
  deconnexionsVolontaires,
  marquerDeconnexionVolontaire,
  estDeconnexionVolontaire,
} from "./pairs.js";

// ════════════════════════════════════════════════════════════
// Sessions
// ════════════════════════════════════════════════════════════
export {
  sessions,
  sessionCourante,
  statut,
  ouvertureEnCours,
  nbSessions,
  aSession,
  ouvrirSession,
  fermerSession,
  infosSession,
  envoyerTexte,
  supprimerTexte,
  rafraichirStatut,
  rafraichirSessionsActives,
  viderSessions,
} from "./sessions.js";

// ════════════════════════════════════════════════════════════
// Permissions
// ════════════════════════════════════════════════════════════
export {
  permissionsByPair,
  mesPermissionsByPair,
  PERMS_DEFAUT,
  PERMS_AUCUNE,
  permsDe,
  mesPermsDe,
  setPermissions,
  setMesPermissions,
  revoquer,
  forcerToutAccorde,
  supprimerPermissions,
  viderPermissions,
} from "./permissions.js";

// ════════════════════════════════════════════════════════════
// Transferts
// ════════════════════════════════════════════════════════════
export {
  transferts,
  transfertsActifs,
  transfertsTermines,
  nbActifs,
  horlogeDebit,
  debitReseau,
  statsSession,
  resetStatsSession,
  updateActifs,
  updateTermines,
  upsertTransfertActif,
  majProgression,
  terminerTransfert,
  mettreEnPause,
  reprendreTransfert,
  viderTransferts,
  pause,
  reprendre,
  annuler,
} from "./transferts.js";

// File d'envoi (priorités + réordonnancement)
export {
  fileEnvoi,
  fileTriee,
  ajouterJobs,
  retirerJob,
  deplacerJob,
  changerPriorite,
  viderFile,
  construireJobs,
  rangPriorite,
} from "./fileEnvoi.js";

// Préférence d'auto-acceptation par pair
export {
  autoAcceptPairs,
  clePair,
  estAutoAccept,
  setAutoAccept,
  payloadAutoAccept,
} from "./autoAccept.js";

// ════════════════════════════════════════════════════════════
// Divers (historique UI, settings UI, onboarding, link)
// ════════════════════════════════════════════════════════════
export {
  historique,
  histFilter,
  histGrouping,
  histLayout,
  onboardingSlide,
  linkRequest,
  linkEnAttente,
  settings,
  DEFAULT_SETTINGS,
  settingsDirty,
  logoutCleanup,
} from "./divers.js";

// ════════════════════════════════════════════════════════════
// Demandes de connexion (défini dans events.js)
// ════════════════════════════════════════════════════════════
export { connectionRequests, repondreConnexion } from "../events.js";

// ════════════════════════════════════════════════════════════
// Messages (chat)
// ════════════════════════════════════════════════════════════
export {
  messagesByPair,
  pushMessage,
  removeMessage,
  updateMessage,
  clearPairMessages,
  viderMessages,
} from "./messages.js";

// ════════════════════════════════════════════════════════════
// Périphérique (NAS)
// ════════════════════════════════════════════════════════════
export {
  periphChemin,
  periphEntrees,
  periphLoading,
  periphErreur,
  periphOperation,
  demarrerOperation,
  arreterOperation,
} from "./periph.js";
