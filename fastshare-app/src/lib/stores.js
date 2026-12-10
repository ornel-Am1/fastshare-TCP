//! Réexport de tous les stores (compatibilité).
//!
//! **Ce fichier est déprécié.** Il ne contient plus de logique : il
//! réexporte simplement `stores/index.js` pour que les vues qui font
//! encore `import { moi } from "./lib/stores.js"` continuent de
//! fonctionner.
//!
//! Les nouvelles vues doivent importer directement depuis
//! `stores/index.js` (ou depuis un store spécifique comme
//! `stores/auth.js`, `stores/pairs.js`, etc.).

export * from "./stores/index.js";

// ════════════════════════════════════════════════════════════
// Alias pour compatibilité avec l'ancienne API
// ════════════════════════════════════════════════════════════

// Ancien nom : `mergePairs` (déjà exporté par pairs.js)
// Ancien nom : `setPairEtat` (déjà exporté par pairs.js)
// Ancien nom : `logoutCleanup` → `deconnecter` (auth.js)
export { deconnecter as logoutCleanup } from "./stores/auth.js";

// Ancien nom : `moi` (déjà exporté par auth.js)
// Ancien nom : `vueActive` (déjà exporté par ui.js)
// Ancien nom : `toast` (déjà exporté par ui.js)
// Ancien nom : `toasts` (déjà exporté par ui.js)
