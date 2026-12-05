<script>
import { onMount, onDestroy } from "svelte";
import {
  vueActive, pairActif, setPairEtat, toast,
  messagesByPair, pushMessage, removeMessage, updateMessage,
} from "../lib/stores.js";
import { envoyer_texte, supprimer_texte, session_fermer } from "../lib/api.js";
import PairPills from "../lib/PairPills.svelte";

let messages = [];
let input = "";
let messagesEl;

$: pair = $pairActif || { id: "", nom: "?", initiale: "?", couleur: "alice" };
$: messages = (pair.id && $messagesByPair[pair.id]) || [];
$: if (messages.length > 0) scrollBas();

function horodatage() {
  return new Date().toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
}

function addMessage(m) {
  if (!pair.id) return;
  pushMessage(pair.id, { expanded: false, ...m });
}

async function send() {
  const text = input.trim();
  if (!text) return;
  const id = crypto.randomUUID();
  addMessage({ id, out: true, text, time: horodatage() });
  input = "";
  scrollBas();
  try {
    await envoyer_texte(id, text, pair.discovery_id || null);
  } catch (e) {
    toast("Erreur", `Envoi échoué : ${e}`, "error");
  }
}

function onMessageRecu(e) {
  const p = e.detail;
  if (!pair || p.pair_pseudo !== pair.nom) return;
  if (messages.some(m => m.id === p.id)) return;
  addMessage({ id: p.id, out: false, text: p.contenu, time: horodatage() });
  scrollBas();
}

function onMessageSupprime(e) {
  const id = e.detail.id;
  if (messages.some(m => m.id === id)) {
    removeMessage(pair.id, id);
  }
}

function scrollBas() {
  setTimeout(() => {
    if (messagesEl) messagesEl.scrollTop = messagesEl.scrollHeight;
  }, 0);
}

function isLong(text) {
  if (!text) return false;
  return text.length > 300 || text.split("\n").length > 6;
}

function toggleExpand(m) {
  updateMessage(pair.id, m.id, { expanded: !m.expanded });
}

async function copyMsg(m) {
  try {
    await navigator.clipboard.writeText(m.text);
    toast("Copié", "Message dans le presse-papiers", "success");
  } catch {
    toast("Erreur", "Impossible de copier", "error");
  }
}

async function deleteMsg(m) {
  if (!confirm("Supprimer ce message pour vous deux ?\n\nLa suppression sera propagée au pair connecté.")) return;
  removeMessage(pair.id, m.id);
  try {
    await supprimer_texte(m.id, pair.discovery_id || null);
  } catch (e) {
    toast("Erreur", `Suppression échouée : ${e}`, "error");
  }
}

onMount(() => {
  window.addEventListener("fs-message-recu", onMessageRecu);
  window.addEventListener("fs-message-supprime", onMessageSupprime);
  scrollBas();
});

onDestroy(() => {
  window.removeEventListener("fs-message-recu", onMessageRecu);
  window.removeEventListener("fs-message-supprime", onMessageSupprime);
});

async function disconnect() {
  if (!confirm(`Fermer la session avec ${pair.nom} ?`)) return;
  try {
    await session_fermer(pair.discovery_id);
  } catch (e) {
    toast("Erreur", `Fermeture échouée : ${e}`, "error");
  }
  if (pair.id) setPairEtat(pair.id, "disconnected");
  toast("Déconnecté", `Session fermée avec ${pair.nom}`, "info");
  vueActive.set("discovery");
}
</script>

<div class="page-shell">
  <div class="page-header">
    <button class="back-btn" on:click={() => vueActive.set("discovery")}>←</button>
    <div class="peer-identity">
      <div class="avatar {pair.couleur}">{pair.initiale}</div>
      <span class="name">{pair.nom}</span>
    </div>
    <PairPills />
    <button class="disconnect-btn" on:click={disconnect}>Déconnecter</button>
  </div>

  <div class="chat-page-body">
    <div class="messages" bind:this={messagesEl}>
      {#if messages.length === 0}
        <div class="chat-empty">
          <div class="ce-icon">💬</div>
          <div class="ce-title">Début de la conversation</div>
          <div class="ce-desc">Envoie un message pour démarrer l'échange avec {pair.nom}.</div>
        </div>
      {/if}

      {#each messages as m (m.id)}
        <div class="msg" class:out={m.out}>
          <div class="avatar sm {m.out ? 'alice' : pair.couleur}">
            {m.out ? "M" : pair.initiale}
          </div>

          <div class="msg-body">
            <div class="bubble" class:clamped={isLong(m.text) && !m.expanded}>
              {m.text}
            </div>

            <div class="msg-meta">
              <span class="time">{m.time}</span>

              <div class="meta-actions">
                {#if isLong(m.text)}
                  <button
                    class="meta-btn expand"
                    on:click={() => toggleExpand(m)}
                    title={m.expanded ? "Réduire" : "Développer"}
                    aria-label={m.expanded ? "Réduire" : "Développer"}
                  >
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
                      stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"
                      width="16" height="16">
                      {#if m.expanded}
                        <polyline points="18 15 12 9 6 15"/>
                      {:else}
                        <polyline points="6 9 12 15 18 9"/>
                      {/if}
                    </svg>
                  </button>
                {/if}

                <button
                  class="meta-btn hover"
                  on:click={() => copyMsg(m)}
                  title="Copier le message"
                  aria-label="Copier"
                >
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
                    stroke-width="2" stroke-linecap="round" stroke-linejoin="round"
                    width="16" height="16">
                    <rect x="9" y="9" width="13" height="13" rx="2" ry="2"/>
                    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>
                  </svg>
                </button>

                <button
                  class="meta-btn hover danger"
                  on:click={() => deleteMsg(m)}
                  title="Supprimer le message"
                  aria-label="Supprimer"
                >
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
                    stroke-width="2" stroke-linecap="round" stroke-linejoin="round"
                    width="16" height="16">
                    <polyline points="3 6 5 6 21 6"/>
                    <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>
                  </svg>
                </button>
              </div>
            </div>
          </div>
        </div>
      {/each}
    </div>

    <div class="composer">
      <input
        type="text"
        bind:value={input}
        placeholder="Message…"
        on:keydown={(e) => e.key === "Enter" && send()}
      />
      <button class="send" on:click={send}>➤</button>
    </div>
  </div>
</div>

<style>
.page-shell { display: flex; flex-direction: column; flex: 1; min-height: 0; }
.page-header {
  padding: 12px 18px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  display: flex;
  align-items: center;
  gap: 16px;
  flex-wrap: wrap;
}
.back-btn {
  width: 32px; height: 32px; border-radius: 7px;
  background: transparent; border: none; color: var(--text-dim); cursor: pointer;
}
.back-btn:hover { background: var(--bg-hover); color: var(--text); }
.peer-identity { display: flex; align-items: center; gap: 12px; }
.avatar {
  width: 36px; height: 36px; border-radius: 50%;
  display: flex; align-items: center; justify-content: center;
  font-weight: 600; font-size: 14px;
}
.avatar.bob { background: #5e35b1; color: #ce93d8; }
.avatar.charlie { background: #00695c; color: #80cbc4; }
.avatar.alice { background: #2b7a85; color: var(--accent); }
.peer-identity .name { font-size: 15px; font-weight: 600; }
.disconnect-btn {
  margin-left: auto; padding: 7px 12px;
  background: rgba(239, 83, 80, 0.08);
  border: 1px solid rgba(239, 83, 80, 0.28);
  color: var(--error); border-radius: 7px;
  cursor: pointer; font-size: 12px; font-family: inherit;
}
.chat-page-body { flex: 1; display: flex; flex-direction: column; min-height: 0; }
.messages {
  flex: 1; overflow-y: auto;
  padding: 24px 28px;
  display: flex; flex-direction: column; gap: 14px;
  min-height: 0; scroll-behavior: smooth;
}
.chat-empty {
  flex: 1; display: flex; flex-direction: column;
  align-items: center; justify-content: center;
  padding: 40px; text-align: center;
}
.ce-icon { font-size: 48px; opacity: 0.2; margin-bottom: 14px; filter: grayscale(0.5); }
.ce-title { font-size: 14px; font-weight: 600; color: var(--text-dim); margin-bottom: 6px; }
.ce-desc { font-size: 12px; color: var(--text-faint); max-width: 280px; line-height: 1.5; }

.msg {
  display: flex; gap: 10px; max-width: 70%;
  align-items: flex-start; min-width: 0;
}
.msg.out { align-self: flex-end; flex-direction: row-reverse; }
.msg-body { min-width: 0; max-width: 100%; display: flex; flex-direction: column; }

.avatar.sm {
  width: 32px; height: 32px; border-radius: 50%;
  display: flex; align-items: center; justify-content: center;
  font-weight: 600; font-size: 13px; flex-shrink: 0; aspect-ratio: 1 / 1;
}

.bubble {
  background: var(--bg-elev);
  padding: 10px 14px;
  border-radius: 14px; border-top-left-radius: 4px;
  line-height: 1.5;
  overflow-wrap: anywhere; word-break: break-word;
  min-width: 0; max-width: 100%;
  white-space: pre-wrap;
}
.bubble.clamped {
  display: -webkit-box;
  -webkit-line-clamp: 6; -webkit-box-orient: vertical;
  overflow: hidden; white-space: normal;
}
.msg.out .bubble {
  background: rgba(77, 208, 225, 0.14);
  border: 1px solid var(--accent-dim);
  border-top-left-radius: 14px; border-top-right-radius: 4px;
}

.msg-meta {
  display: flex; align-items: center; justify-content: space-between;
  gap: 8px; margin-top: 4px; padding: 0 2px; min-height: 18px;
}
.msg.out .msg-meta { flex-direction: row-reverse; }

.time { font-size: 10px; color: var(--text-faint); flex-shrink: 0; }

.meta-actions { display: flex; align-items: center; gap: 2px; }

.meta-btn {
  background: transparent; border: none; color: var(--text-faint);
  cursor: pointer; padding: 3px 5px; border-radius: 4px;
  display: flex; align-items: center; justify-content: center;
  transition: opacity 0.15s, background 0.15s, color 0.15s;
  font-family: inherit;
}
.meta-btn:hover { background: rgba(255, 255, 255, 0.08); color: var(--text); }
.meta-btn.danger:hover {
  background: rgba(239, 83, 80, 0.12); color: var(--error);
}
.meta-btn.expand { color: var(--accent); }
.meta-btn.expand:hover { background: rgba(77, 208, 225, 0.12); color: var(--accent); }

.meta-btn.hover { opacity: 0; transition: opacity 0.15s, background 0.15s, color 0.15s; }
.msg:hover .meta-btn.hover { opacity: 1; }

.composer {
  padding: 14px 20px; border-top: 1px solid var(--border);
  display: flex; gap: 8px; background: var(--bg-panel);
}
.composer input {
  flex: 1; background: var(--bg-elev);
  border: 1px solid var(--border-strong);
  color: var(--text); padding: 11px 16px;
  border-radius: 10px; font-size: 14px; outline: none;
}
.composer input:focus { border-color: var(--accent-dim); }
.composer .send {
  background: var(--accent); color: #000;
  border: none; width: 42px; height: 42px;
  border-radius: 10px; cursor: pointer; font-size: 16px;
}

@media (max-width: 800px) {
  .page-header { padding: 10px 14px; gap: 10px; }
  .messages { padding: 16px 18px; }
  .msg { max-width: 85%; }
  .composer { padding: 10px 14px; }
  .composer .send { width: 38px; height: 38px; font-size: 14px; }
}

@media (max-width: 550px) {
  .page-header { padding: 8px 10px; gap: 8px; flex-wrap: wrap; }
  .back-btn { width: 28px; height: 28px; font-size: 12px; }
  .avatar { width: 30px; height: 30px; font-size: 12px; }
  .peer-identity .name { font-size: 13px; }
  .disconnect-btn { padding: 5px 9px; font-size: 11px; }
  .messages { padding: 12px; gap: 10px; }
  .msg { max-width: 90%; gap: 6px; }
  .avatar.sm { width: 26px; height: 26px; font-size: 11px; }
  .bubble { padding: 8px 11px; font-size: 13px; }
  .composer { padding: 8px 10px; gap: 6px; }
  .composer input { padding: 9px 12px; font-size: 13px; border-radius: 8px; }
  .composer .send { width: 36px; height: 36px; border-radius: 8px; }
}

@media (hover: none) {
  .meta-btn.hover { opacity: 1; }
}
</style>
