// The calls the interface makes. Every core call goes to one Tauri command, `bx`, which runs a command of the compiled BoxLang core
// (bx/App.bxs) and returns its envelope. Outside Tauri (plain `vite` in a browser) the demo backend answers with the same shapes, so the
// screens can be built and tested without the app.
import { invoke } from "@tauri-apps/api/core";
import { demo } from "./demo";

/** The answer of every core command, the same envelope as `bxos --json`. */
export type Envelope<T> = { schema: number; command: string; version: string; ok: boolean; exit: number; data: T; warnings: string[]; error?: string };

export type VersionData = { version: string };

const inTauri = "__TAURI_INTERNALS__" in window;

/** Runs a core command. `input` is sent as a JSON object. */
export async function bx<T>(command: string, input: object = {}): Promise<Envelope<T>> {
  const json = JSON.stringify(input);
  const answer = inTauri ? await invoke<string>("bx", { command, json }) : await demo(command, json);
  return JSON.parse(answer) as Envelope<T>;
}

export const api = {
  version: () => bx<VersionData>("version"),
};
