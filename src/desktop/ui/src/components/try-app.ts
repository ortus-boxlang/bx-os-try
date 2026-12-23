import { LitElement, css, html } from "lit";
import { customElement, state } from "lit/decorators.js";
import { api } from "../api";

/** The app's window. For now the start screen's frame: the name and the core's version. */
@customElement("try-app")
export class TryApp extends LitElement {
  @state() private version = "";
  @state() private error = "";

  static styles = css`
    :host { display: flex; min-height: 100vh; align-items: center; justify-content: center; background: #0b1220; color: #e6edf6; font-family: system-ui, sans-serif; }
    main { text-align: center; }
    h1 { font-size: 2rem; margin: 0 0 0.5rem; }
    p { color: #8aa0b8; margin: 0; }
    .error { color: #ff7b72; }
  `;

  async connectedCallback() {
    super.connectedCallback();
    const answer = await api.version();
    if (answer.ok) this.version = answer.data.version;
    else this.error = answer.error ?? "The core did not answer";
  }

  render() {
    return html`<main>
      <h1>Try BxOS</h1>
      ${this.error ? html`<p class="error">${this.error}</p>` : html`<p data-test="version">Version ${this.version}</p>`}
    </main>`;
  }
}
