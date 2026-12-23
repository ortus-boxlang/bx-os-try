// The demo backend: answers the core's commands in a browser, with the same envelope, so the screens work without the app.
const VERSION = "0.1.0";

export async function demo(command: string, _json: string): Promise<string> {
  const envelope = (ok: boolean, exit: number, data: object, error?: string) =>
    JSON.stringify({ schema: 1, command, version: VERSION, ok, exit, data, warnings: [], ...(error ? { error } : {}) });
  switch (command) {
    case "version":
      return envelope(true, 0, { version: VERSION });
    default:
      return envelope(false, 2, {}, `Unknown command: ${command}`);
  }
}
