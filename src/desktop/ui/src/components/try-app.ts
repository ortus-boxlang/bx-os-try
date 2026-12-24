import { LitElement, css, html, nothing } from "lit";
import { customElement, state } from "lit/decorators.js";
import { api, type MachineState, type Settings } from "../api";
import { icons } from "../icons";
import { theme } from "../theme";
import "./try-settings";

const WORDS: Record<MachineState["state"], string> = {
  stopped: "Stopped",
  starting: "Starting",
  running: "Running",
  stopping: "Shutting down",
  crashed: "Stopped unexpectedly",
};

/** The start screen: BxOS, its state and the Start or Stop button, the machine's settings and what the guest reports. */
@customElement("try-app")
export class TryApp extends LitElement {
  @state() private version = "";
  @state() private settings: Settings | null = null;
  @state() private machine: MachineState = { state: "stopped", pid: null, startedAt: null, exit: null, guest: { hello: null, status: null } };
  @state() private error = "";
  @state() private warnings: string[] = [];
  /** The fix when QEMU cannot use this computer's hypervisor ("" when it can); shown before BxOS starts. */
  @state() private hostFix = "";
  @state() private busy = false;
  @state() private editing = false;
  @state() private now = Date.now();
  private clock = 0;

  static styles = [
    theme,
    css`
      :host { display: block; min-height: 100vh; background: var(--bg); overflow: hidden; position: relative; }
      .backdrop { position: fixed; inset: 0; pointer-events: none;
        background:
          radial-gradient(900px 520px at 8% -10%, rgba(0, 255, 120, 0.13), transparent 60%),
          radial-gradient(800px 600px at 110% 110%, rgba(8, 124, 255, 0.18), transparent 60%),
          radial-gradient(600px 400px at 70% 10%, rgba(0, 219, 255, 0.07), transparent 60%); }
      .grid { position: fixed; inset: 0; pointer-events: none; opacity: 0.35;
        background-image: linear-gradient(rgba(255,255,255,0.025) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.025) 1px, transparent 1px);
        background-size: 44px 44px; mask-image: radial-gradient(ellipse at 30% 30%, black 20%, transparent 75%); }

      header { position: relative; display: flex; align-items: center; gap: 10px; padding: 16px 24px; }
      header img { width: 26px; height: 26px; }
      header .name { font-weight: 700; letter-spacing: -0.01em; }
      header .version { font-family: var(--mono); font-size: 11px; color: var(--faint); padding: 2px 8px; border: 1px solid var(--line); border-radius: 999px; }
      header .spacer { flex: 1; }

      main { position: relative; display: grid; grid-template-columns: 1.15fr 1fr; gap: 18px; padding: 4px 24px 24px; height: calc(100vh - 70px); box-sizing: border-box; }

      .hero { position: relative; display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; padding: 28px; overflow: hidden; }
      .hero::before { content: ""; position: absolute; inset: -1px; border-radius: inherit; padding: 1px; background: var(--brand); opacity: 0.25;
        -webkit-mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0); -webkit-mask-composite: xor; mask-composite: exclude; pointer-events: none; }
      .logo { position: relative; width: min(300px, 70%); margin-bottom: 6px; }
      .logo img { width: 100%; display: block; filter: drop-shadow(0 18px 40px rgba(0, 219, 255, 0.22)); transition: filter 0.6s; }
      .logo .glow { position: absolute; inset: 18% 22% 30%; border-radius: 50%; background: var(--brand); filter: blur(46px); opacity: 0; transition: opacity 0.8s; }
      :host([data-state="running"]) .logo .glow { opacity: 0.35; animation: breathe 4s ease-in-out infinite; }
      :host([data-state="starting"]) .logo .glow, :host([data-state="stopping"]) .logo .glow { opacity: 0.2; animation: breathe 1.4s ease-in-out infinite; }
      @keyframes breathe { 50% { opacity: 0.12; transform: scale(0.92); } }
      h1 { margin: 0; font-size: 44px; font-weight: 800; letter-spacing: -0.03em; background: var(--brand); -webkit-background-clip: text; background-clip: text; color: transparent; }
      .tagline { margin: 4px 0 18px; color: var(--muted); font-size: 14px; }

      .pill { display: inline-flex; align-items: center; gap: 8px; padding: 6px 12px 6px 10px; border-radius: 999px; font-size: 12.5px; font-weight: 600; background: var(--glass-strong); border: 1px solid var(--line); }
      .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--faint); box-shadow: 0 0 0 3px rgba(255,255,255,0.05); }
      .pill.running .dot { background: var(--green); box-shadow: 0 0 12px var(--green); }
      .pill.starting .dot, .pill.stopping .dot { background: var(--yellow); animation: blink 1s ease-in-out infinite; }
      .pill.crashed { color: #ffd0d9; } .pill.crashed .dot { background: var(--red); }
      .pill .uptime { font-family: var(--mono); font-weight: 500; color: var(--muted); }
      @keyframes blink { 50% { opacity: 0.3; } }

      .actions { display: flex; gap: 10px; margin-top: 20px; align-items: center; }
      .start { display: inline-flex; align-items: center; gap: 10px; padding: 14px 28px; border-radius: 14px; background: var(--brand); color: var(--ink); font-weight: 750; font-size: 15px;
        box-shadow: 0 12px 34px rgba(0, 219, 255, 0.28), inset 0 1px 0 rgba(255,255,255,0.4); transition: transform 0.15s, box-shadow 0.15s; }
      .start:hover:not(:disabled) { transform: translateY(-1px); box-shadow: 0 16px 40px rgba(0, 219, 255, 0.36), inset 0 1px 0 rgba(255,255,255,0.4); }
      .start:active:not(:disabled) { transform: translateY(0); }
      .stop { display: inline-flex; align-items: center; gap: 10px; padding: 13px 24px; border-radius: 14px; font-weight: 650; font-size: 15px; background: rgba(255,255,255,0.07); border: 1px solid rgba(255,255,255,0.14); transition: 0.15s; }
      .stop:hover:not(:disabled) { background: rgba(255, 92, 122, 0.14); border-color: rgba(255, 92, 122, 0.45); color: #ffd0d9; }
      .link { font-size: 12.5px; color: var(--muted); text-decoration: underline; text-underline-offset: 3px; }
      .link:hover { color: var(--text); }

      .notice { margin-top: 18px; display: flex; gap: 10px; align-items: flex-start; text-align: left; font-size: 13px; padding: 10px 14px; border-radius: 12px; max-width: 420px; }
      .notice.error { background: rgba(255, 92, 122, 0.1); border: 1px solid rgba(255, 92, 122, 0.3); color: #ffd0d9; }
      .notice.warn { background: rgba(255, 245, 0, 0.06); border: 1px solid rgba(255, 245, 0, 0.2); color: #f7f3b0; }
      .notice button { margin-left: auto; white-space: nowrap; color: var(--text); font-weight: 600; text-decoration: underline; text-underline-offset: 3px; }
      .notice .icon { margin-top: 1px; }

      .side { display: flex; flex-direction: column; gap: 18px; min-height: 0; }
      .card { padding: 18px 20px; }
      .card h2 { margin: 0; font-size: 15px; font-weight: 700; letter-spacing: -0.01em; }
      .card .head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
      .rows { display: grid; gap: 2px; }
      .row { display: grid; grid-template-columns: 22px 96px 1fr; align-items: center; gap: 8px; padding: 6px 0; border-top: 1px solid var(--line); font-size: 13.5px; }
      .row:first-child { border-top: 0; }
      .row .icon { color: var(--cyan); }
      .row .key { color: var(--muted); }
      .row .value { text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 550; }
      .row .value.mono { font-family: var(--mono); font-size: 12.5px; font-weight: 500; }
      .row .value.off { color: var(--faint); font-weight: 500; }

      .guest { flex: 1; display: flex; flex-direction: column; min-height: 0; }
      .guest .rows { overflow: auto; min-height: 0; }
      .row.top { align-items: start; } .row.top .key, .row.top .icon { margin-top: 2px; }
      .empty { flex: 1; display: grid; place-items: center; text-align: center; color: var(--faint); font-size: 13.5px; padding: 12px; }
      .empty .bars { display: grid; gap: 8px; width: 220px; margin: 0 auto 14px; }
      .empty .bars span { height: 9px; border-radius: 6px; background: linear-gradient(90deg, rgba(255,255,255,0.04), rgba(255,255,255,0.09), rgba(255,255,255,0.04)); background-size: 200% 100%; }
      :host([data-state="starting"]) .empty .bars span, :host([data-state="running"]) .empty .bars span { animation: shimmer 1.4s linear infinite; }
      @keyframes shimmer { to { background-position: -200% 0; } }
      .badge { font-size: 11.5px; font-weight: 650; padding: 3px 9px; border-radius: 999px; }
      .badge.ready { background: rgba(0, 255, 120, 0.12); color: var(--green); border: 1px solid rgba(0, 255, 120, 0.25); }
      .badge.login { background: rgba(0, 219, 255, 0.1); color: var(--cyan); border: 1px solid rgba(0, 219, 255, 0.25); }
      .badge.wait { background: var(--glass-strong); color: var(--muted); border: 1px solid var(--line); }
      .chips { display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; }
      .chip { font-family: var(--mono); font-size: 11px; padding: 2px 8px; border-radius: 6px; background: rgba(0, 219, 255, 0.08); color: #9eeaff; border: 1px solid rgba(0, 219, 255, 0.18); }
    `,
  ];

  async connectedCallback() {
    super.connectedCallback();
    const [version, settings, machine, host] = await Promise.all([api.version(), api.settings(), api.state(), api.hostCheck()]);
    if (version.ok) this.version = version.data.version;
    if (host.ok) this.hostFix = host.data.fix;
    if (settings.ok) this.settings = settings.data;
    this.show(machine);
    await api.onState((s) => this.show(s));
    this.clock = window.setInterval(() => (this.now = Date.now()), 1000);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    clearInterval(this.clock);
  }

  /** Takes a new machine state. */
  private show(machine: MachineState) {
    this.machine = machine;
    this.dataset.state = machine.state;
    if (machine.state !== "stopping") this.busy = false;
    // launch warnings (no hypervisor, no virgl) are about the run that just ended
    if (machine.state === "stopped") this.warnings = [];
  }

  private async start() {
    this.busy = true;
    this.error = "";
    this.warnings = [];
    try {
      const plan = await api.start();
      if (plan.ok) this.warnings = plan.warnings;
      else {
        this.error = plan.error ?? "BxOS could not start";
        this.busy = false;
      }
    } catch (e) {
      this.error = String(e);
      this.busy = false;
    }
  }

  private async stop(force = false) {
    this.busy = true;
    await api.stop(force);
  }

  private uptime(): string {
    if (this.machine.state !== "running" || !this.machine.startedAt) return "";
    const s = Math.max(0, Math.floor((this.now - this.machine.startedAt) / 1000));
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
    return h ? `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}` : `${m}:${String(sec).padStart(2, "0")}`;
  }

  private row(icon: unknown, key: string, value: unknown, kind = "") {
    return html`<div class="row">${icon}<span class="key">${key}</span><span class="value ${kind}" title=${typeof value === "string" ? value : ""}>${value}</span></div>`;
  }

  private file(path: string) {
    return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
  }

  render() {
    const m = this.machine;
    const up = m.state === "starting" || m.state === "running" || m.state === "stopping";
    const s = this.settings;
    const g = m.guest.status;
    return html`
      <div class="backdrop"></div><div class="grid"></div>
      <header>
        <img src="/brand/bxos-icon.svg" alt="" />
        <span class="name">Try BxOS</span>
        ${this.version ? html`<span class="version">v${this.version}</span>` : nothing}
        <span class="spacer"></span>
        <button class="ghost" data-test="open-settings" @click=${() => (this.editing = true)} ?disabled=${up}>${icons.settings} Settings</button>
      </header>
      <main>
        <section class="hero glass">
          <div class="logo"><div class="glow"></div><img src="/brand/bxos-laptop.svg" alt="BxOS" /></div>
          <h1>BxOS</h1>
          <p class="tagline">The BoxLang developer OS, right here in a window.</p>
          <span class="pill ${m.state}" data-test="state"><span class="dot"></span>${WORDS[m.state]}${this.uptime() ? html`<span class="uptime">${this.uptime()}</span>` : nothing}</span>
          <div class="actions">
            ${up
              ? html`<button class="stop" data-test="stop" @click=${() => this.stop(false)} ?disabled=${this.busy || m.state === "stopping"}>${icons.power} Shut down</button>
                  ${m.state === "stopping" ? html`<button class="link" data-test="force" @click=${() => this.stop(true)}>Turn off now</button>` : nothing}`
              : html`<button class="start" data-test="start" @click=${this.start} ?disabled=${this.busy}>${icons.play} Start BxOS</button>`}
          </div>
          ${this.error
            ? html`<div class="notice error" data-test="error">${icons.alert}<span>${this.error}</span>
                ${this.error.includes("Settings") ? html`<button @click=${() => (this.editing = true)}>Open settings</button>` : nothing}</div>`
            : nothing}
          ${m.state === "crashed" && m.exit ? html`<div class="notice error">${icons.alert}<span>${m.exit.reason}${m.exit.code !== null ? ` (exit ${m.exit.code})` : ""}</span></div>` : nothing}
          ${this.hostFix && !this.warnings.includes(this.hostFix) ? html`<div class="notice warn" data-test="host-fix">${icons.alert}<span>${this.hostFix}</span></div>` : nothing}
          ${this.warnings.map((w) => html`<div class="notice warn">${icons.alert}<span>${w}</span></div>`)}
        </section>

        <section class="side">
          <div class="card glass">
            <div class="head"><h2>This machine</h2><button class="ghost" @click=${() => (this.editing = true)} ?disabled=${up}>Edit</button></div>
            ${s
              ? html`<div class="rows">
                  ${this.row(icons.disk, "Image", s.image ? this.file(s.image) : html`<span class="off">Not chosen</span>`, s.image ? "mono" : "")}
                  ${this.row(icons.cpu, "CPUs", `${s.cpus} cores`)}
                  ${this.row(icons.memory, "Memory", `${(s.memoryMb / 1024).toFixed(s.memoryMb % 1024 ? 1 : 0)} GB`)}
                  ${this.row(icons.display, "Graphics", s.gpu === "virgl" ? "3D accelerated" : "Software")}
                  ${this.row(icons.terminal, "SSH", s.ssh ? `localhost:${s.sshPort}` : "Off", s.ssh ? "mono" : "off")}
                  ${this.row(icons.folder, "Shared", s.sharedFolder ? this.file(s.sharedFolder) : "None", s.sharedFolder ? "mono" : "off")}
                </div>`
              : nothing}
          </div>

          <div class="card glass guest" data-test="guest">
            <div class="head"><h2>Inside BxOS</h2>
              ${g ? html`<span class="badge ${g.desktop || "wait"}">${g.desktop === "ready" ? "Desktop ready" : g.desktop === "login" ? "At login" : "Booting"}</span>`
                  : up ? html`<span class="badge wait">${m.guest.hello ? "Connected" : "Waiting for BxOS"}</span>` : nothing}
            </div>
            ${g
              ? html`<div class="rows">
                  ${this.row(icons.shield, "BxOS", g.bxos || "unknown", "mono")}
                  ${this.row(icons.disk, "Image", [g.image, g.snapshot].filter(Boolean).join(" · ") || "unknown", "mono")}
                  ${this.row(icons.cpu, "Kernel", g.kernel.running || "unknown", "mono")}
                  ${this.row(icons.check, "Guest tools", g.package || "unknown", "mono")}
                  <div class="row top">${icons.display}<span class="key">Bridges</span><span class="chips">${g.ports.map((p) => html`<span class="chip">${p}</span>`)}</span></div>
                </div>`
              : html`<div class="empty"><div>
                  <div class="bars"><span></span><span style="width:80%"></span><span style="width:60%"></span></div>
                  ${up ? "BxOS is booting. Its versions show here once it says hello." : "Start BxOS to see what is inside: versions, kernel and the bridges to your computer."}
                </div></div>`}
          </div>
        </section>
      </main>
      ${this.editing && s
        ? html`<try-settings .settings=${s} @saved=${(e: CustomEvent<Settings>) => { this.settings = e.detail; this.editing = false; this.error = ""; }} @close=${() => (this.editing = false)}></try-settings>`
        : nothing}
    `;
  }
}
