//! Préférence « accepter automatiquement les connexions de ce pair ».
//!
//! La préférence est purement locale (localStorage) et rattachée à
//! l'identité stable de l'appareil (device_id / account_id). Elle ne
//! modifie pas les permissions backend : elle se contente d'accepter les
//! demandes de connexion entrantes de ce pair sans passer par la popup.

import { writable, get } from "svelte/store";

const CLE = "fastshare_auto_accept";

function charger() {
  try {
    const raw = localStorage.getItem(CLE);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function persister(valeur) {
  try {
    localStorage.setItem(CLE, JSON.stringify(valeur));
  } catch {
    // quota / mode privé : la préférence reste en mémoire
  }
}

/** Map { device_id|account_id: boolean }. */
export const autoAcceptPairs = writable(charger());

/** Clé stable d'un pair (UI ou payload de connexion). */
export function clePair(pair) {
  if (!pair) return "";
  return (
    pair.device_id ||
    pair.pair_device_id ||
    pair.id ||
    pair.account_id ||
    pair.pair_account_id ||
    pair.nom ||
    pair.pair_pseudo ||
    pair.pseudo ||
    ""
  );
}

/** Le pair est-il configuré pour accepter automatiquement ? */
export function estAutoAccept(pair) {
  const cle = clePair(pair);
  return cle ? !!get(autoAcceptPairs)[cle] : false;
}

/** Active/désactive l'auto-acceptation pour un pair. */
export function setAutoAccept(pair, actif) {
  const cle = clePair(pair);
  if (!cle) return;
  autoAcceptPairs.update((map) => {
    const nv = { ...map, [cle]: !!actif };
    persister(nv);
    return nv;
  });
}

/**
 * Répond à une demande de connexion entrante. On compare d'abord les
 * identifiants stables ; le pseudo seul n'est utilisé qu'en dernier
 * recours (payload dépourvu d'identifiants).
 */
export function payloadAutoAccept(payload) {
  if (!payload) return false;
  const map = get(autoAcceptPairs);
  const cles = [
    payload.pair_device_id,
    payload.pair_account_id,
    payload.pair_pseudo,
  ].filter(Boolean);
  return cles.some((c) => map[c]);
}
