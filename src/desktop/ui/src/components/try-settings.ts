import { LitElement, css, html, nothing } from "lit";
import { customElement, property, state } from "lit/decorators.js";
import { api, type Settings } from "../api";
import { icons } from "../icons";
import { theme } from "../theme";

/** The settings drawer: the image, CPUs, memory, graphics, SSH and the shared folder. The core checks and saves them. */
@customElement("try-settings")
export class TrySettings extends LitElement {
  @property({ attribute: false }) settings!: Settings;
  @state() private draft!: Settings;
  @state() private error = "";
  @state() private saving = false;

  static styles = [
    theme,
    css`
      .scrim { position: fixed; inset: 0; background: rgba(2, 8, 16, 0.55); backdrop-filter: blur(3px); animation: fade 0.2s ease-out; }
      aside { position: fixed; top: 0; right: 0; bottom: 0; width: 400px; max-width: 100%; display: flex; flex-direction: column;
        background: linear-gradient(180deg, #0a1a2e, #071324); border-left: 1px solid var(--line); box-shadow: -30px 0 60px rgba(0,0,0,0.45); animation: slide 0.25s cubic-bezier(.2,.8,.2,1); }
      @keyframes fade { from { opacity: 0; } }
      @keyframes slide { from { transform: translateX(40px); opacity: 0; } }
      .top { display: flex; align-items: center; justify-content: space-between; padding: 20px 22px 8px; }
      h2 { margin: 0; font-size: 18px; font-weight: 750; letter-spacing: -0.01em; }
      .close { padding: 6px; border-radius: 8px; color: var(--muted); } .close:hover { color: var(--text); background: var(--glass-strong); }
      .body { flex: 1; overflow: auto; padding: 8px 22px 22px; display: grid; gap: 22px; align-content: start; }
      .field { display: grid; gap: 8px; }
      .field .top-line { display: flex; justify-content: space-between; align-items: baseline; }
      .field .value { font-family: var(--mono); font-size: 12.5px; color: var(--cyan); }
      .hint { font-size: 12px; color: var(--faint); line-height: 1.45; }
      .path { display: flex; gap: 8px; }
      .path input { flex: 1; min-width: 0; }
      input[type="text"], input[type="number"] { font: inherit; font-family: var(--mono); font-size: 12.5px; color: var(--text); background: rgba(0,0,0,0.25); border: 1px solid var(--line); border-radius: 10px; padding: 9px 11px; }
      input[type="text"]::placeholder { color: var(--faint); font-family: var(--font); }
      input[type="range"] { width: 100%; accent-color: var(--cyan); }
      .segmented { display: grid; grid-template-columns: 1fr 1fr; padding: 3px; border-radius: 12px; background: rgba(0,0,0,0.25); border: 1px solid var(--line); }
      .segmented button { padding: 8px; border-radius: 9px; font-size: 13px; color: var(--muted); font-weight: 600; }
      .segmented button[aria-pressed="true"] { background: var(--glass-strong); color: var(--text); box-shadow: inset 0 0 0 1px rgba(0, 219, 255, 0.35); }
      .switch { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
      .toggle { width: 42px; height: 24px; border-radius: 999px; background: rgba(255,255,255,0.12); position: relative; transition: 0.2s; flex: none; }
      .toggle::after { content: ""; position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: 0.2s; }
      .toggle[aria-checked="true"] { background: var(--brand); }
      .toggle[aria-checked="true"]::after { left: 21px; }
      .port { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--muted); }
      .port input { width: 90px; }
      .error { display: flex; gap: 8px; font-size: 13px; color: #ffd0d9; background: rgba(255, 92, 122, 0.1); border: 1px solid rgba(255, 92, 122, 0.3); border-radius: 10px; padding: 9px 12px; }
      .foot { display: flex; justify-content: flex-end; gap: 10px; padding: 16px 22px; border-top: 1px solid var(--line); }
      .save { padding: 10px 20px; border-radius: 11px; background: var(--brand); color: var(--ink); font-weight: 750; box-shadow: 0 8px 24px rgba(0, 219, 255, 0.25); }
    `,
  ];

  connectedCallback() {
    super.connectedCallback();
    this.draft = { ...this.settings };
  }

  private change(values: Partial<Settings>) {
    this.draft = { ...this.draft, ...values };
  }

  private async save() {
    this.saving = true;
    const { schema: _, ...values } = this.draft;
    const answer = await api.saveSettings(values);
    this.saving = false;
    if (!answer.ok) {
      this.error = answer.error ?? "The settings were not saved";
      return;
    }
    this.dispatchEvent(new CustomEvent("saved", { detail: answer.data }));
  }

  private close() {
    this.dispatchEvent(new CustomEvent("close"));
  }

  render() {
    const d = this.draft;
    const maxCpus = Math.min(16, Math.max(2, navigator.hardwareConcurrency || 8));
    return html`
      <div class="scrim" @click=${this.close}></div>
      <aside role="dialog" aria-label="Settings" @keydown=${(e: KeyboardEvent) => e.key === "Escape" && this.close()}>
        <div class="top"><h2>Settings</h2><button class="close" @click=${this.close} aria-label="Close">${icons.close}</button></div>
        <div class="body">
          <div class="field">
            <span class="label">BxOS image</span>
            <div class="path">
              <input type="text" data-test="image" placeholder="Choose a .img or .qcow2 file" .value=${d.image} @change=${(e: Event) => this.change({ image: (e.target as HTMLInputElement).value })} />
              <button class="ghost" @click=${async () => { const p = await api.pickImage(); if (p) this.change({ image: p }); }}>${icons.disk} Browse</button>
            </div>
            <span class="hint">A Try BxOS image for this computer's CPU. Changes inside BxOS are kept in this file.</span>
          </div>

          <div class="field">
            <div class="top-line"><span class="label">CPUs</span><span class="value">${d.cpus} cores</span></div>
            <input type="range" min="1" max=${maxCpus} step="1" .value=${String(Math.min(d.cpus, maxCpus))} @input=${(e: Event) => this.change({ cpus: Number((e.target as HTMLInputElement).value) })} />
          </div>

          <div class="field">
            <div class="top-line"><span class="label">Memory</span><span class="value">${d.memoryMb / 1024} GB</span></div>
            <input type="range" min="2048" max="16384" step="1024" .value=${String(d.memoryMb)} @input=${(e: Event) => this.change({ memoryMb: Number((e.target as HTMLInputElement).value) })} />
            <span class="hint">4 GB is enough to try BxOS; give it more for builds and containers.</span>
          </div>

          <div class="field">
            <span class="label">Graphics</span>
            <div class="segmented">
              <button aria-pressed=${d.gpu === "virgl"} @click=${() => this.change({ gpu: "virgl" })}>3D accelerated</button>
              <button aria-pressed=${d.gpu === "cpu"} @click=${() => this.change({ gpu: "cpu" })}>Software</button>
            </div>
            <span class="hint">3D acceleration (virgl) works on Linux hosts for now. Elsewhere BxOS draws with the CPU.</span>
          </div>

          <div class="field">
            <div class="switch">
              <div><div class="label">SSH</div><div class="hint">Reach BxOS from this computer with ssh.</div></div>
              <button class="toggle" role="switch" aria-checked=${d.ssh} aria-label="SSH" @click=${() => this.change({ ssh: !d.ssh })}></button>
            </div>
            ${d.ssh
              ? html`<div class="port">ssh -p
                  <input type="number" min="1024" max="65535" .value=${String(d.sshPort)} @change=${(e: Event) => this.change({ sshPort: Number((e.target as HTMLInputElement).value) })} />
                  you@localhost</div>`
              : nothing}
          </div>

          <div class="field">
            <span class="label">Shared folder</span>
            <div class="path">
              <input type="text" placeholder="None" .value=${d.sharedFolder} @change=${(e: Event) => this.change({ sharedFolder: (e.target as HTMLInputElement).value })} />
              <button class="ghost" @click=${async () => { const p = await api.pickFolder(); if (p) this.change({ sharedFolder: p }); }}>${icons.folder} Choose</button>
            </div>
            <span class="hint">Shared with BxOS while it runs. Linux and macOS hosts for now.</span>
          </div>

          ${this.error ? html`<div class="error" data-test="settings-error">${icons.alert}<span>${this.error}</span></div>` : nothing}
        </div>
        <div class="foot">
          <button class="ghost" @click=${this.close}>Cancel</button>
          <button class="save" data-test="save" @click=${this.save} ?disabled=${this.saving}>Save</button>
        </div>
      </aside>
    `;
  }
}
