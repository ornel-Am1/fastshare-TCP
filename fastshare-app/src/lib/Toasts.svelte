<script>
  import { toasts } from "./stores.js";
</script>

<div class="toast-container">
  {#each $toasts as t (t.id)}
    <div class="toast toast-{t.type}">
      <div class="toast-icon">{t.icon}</div>
      <div class="toast-content">
        <div class="toast-title">{t.title}</div>
        <div class="toast-msg">{t.msg}</div>
      </div>
    </div>
  {/each}
</div>

<style>
  .toast-container {
    position: fixed;
    bottom: 20px;
    right: 20px;
    z-index: 9999;
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 360px;
    pointer-events: none;
  }
  .toast {
    background: var(--bg-panel);
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    padding: 14px 18px;
    box-shadow: 0 8px 30px rgba(0, 0, 0, 0.6);
    display: flex;
    align-items: center;
    gap: 12px;
    animation: slideIn 0.3s ease;
    pointer-events: auto;
  }
  @keyframes slideIn {
    from { transform: translateX(120%); opacity: 0; }
    to { transform: translateX(0); opacity: 1; }
  }
  .toast-info { border-left: 3px solid var(--accent); }
  .toast-success { border-left: 3px solid var(--success); }
  .toast-warning { border-left: 3px solid var(--warning); }
  .toast-error { border-left: 3px solid var(--error); }
  .toast-icon { font-size: 20px; flex-shrink: 0; }
  .toast-content { flex: 1; min-width: 0; }
  .toast-title { font-size: 13px; font-weight: 600; margin-bottom: 2px; }
  .toast-msg { font-size: 12px; color: var(--text-dim); line-height: 1.4; }

  @media (max-width: 550px) {
    .toast-container {
      bottom: 12px;
      right: 12px;
      left: 12px;
      max-width: none;
    }
  }
</style>
