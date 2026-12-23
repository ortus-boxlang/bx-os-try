// The BxOS look: the Ortus palette (assets/brand/README.md in bx-os) on the deep navy of the BxOS logo's screen.
import { css } from "lit";

export const theme = css`
  :host {
    --green: #00ff78;
    --cyan: #00dbff;
    --blue: #087cff;
    --yellow: #fff500;
    --red: #ff5c7a;
    --ink: #04121f;
    --bg: #050d18;
    --screen: #06182c;
    --text: #e8f2ff;
    --muted: #8ea3bd;
    --faint: #5b6f88;
    --line: rgba(255, 255, 255, 0.08);
    --glass: rgba(255, 255, 255, 0.035);
    --glass-strong: rgba(255, 255, 255, 0.06);
    --brand: linear-gradient(135deg, var(--green) 0%, var(--cyan) 50%, var(--blue) 100%);
    --radius: 18px;
    --font: "Inter", "SF Pro Text", "Segoe UI Variable", "Segoe UI", system-ui, -apple-system, "Ubuntu", "Cantarell", sans-serif;
    --mono: "JetBrains Mono", "SF Mono", "Cascadia Code", ui-monospace, "Menlo", "Consolas", monospace;
    font-family: var(--font);
    color: var(--text);
  }
  button { font: inherit; color: inherit; cursor: pointer; border: 0; background: none; }
  button:disabled { cursor: default; opacity: 0.55; }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--cyan); outline-offset: 2px; }
  .glass { background: var(--glass); border: 1px solid var(--line); border-radius: var(--radius); backdrop-filter: blur(18px); }
  .label { font-size: 11px; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: var(--faint); }
  .ghost { padding: 8px 12px; border-radius: 10px; color: var(--muted); border: 1px solid var(--line); background: var(--glass); transition: 0.15s; display: inline-flex; align-items: center; gap: 8px; }
  .ghost:hover:not(:disabled) { color: var(--text); background: var(--glass-strong); border-color: rgba(255, 255, 255, 0.16); }
  svg.icon { width: 16px; height: 16px; flex: none; }
`;
