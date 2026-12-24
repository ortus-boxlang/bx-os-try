// The calls the interface makes. Core calls go to one Tauri command, `bx`, which runs a command of the compiled BoxLang core
// (bx/App.bxs) and returns its envelope; the machine has its own commands and events (app/src/main.rs). Outside Tauri (plain `vite` in
// a browser) the demo backend answers with the same shapes, so the screens can be built and tested without the app.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { demo } from "./demo";

/** The answer of every core command, the same envelope as `bxos --json`. */
export type Envelope<T> = { schema: number; command: string; version: string; ok: boolean; exit: number; data: T; warnings: string[]; error?: string };

export type VersionData = { version: string };

/** The machine's settings (bx/bxtryapp/models/Settings.bx). */
export type Settings = { schema: number; image: string; cpus: number; memoryMb: number; gpu: "virgl" | "cpu"; ssh: boolean; sshPort: number; sharedFolder: string };

/** The guest's status report after the core's checks (bx/bxtryapp/models/GuestMessage.bx). */
export type GuestStatus = {
  kind: "status"; bxos: string; package: string; image: string; snapshot: string; edition: string; arch: string;
  kernel: { running: string; installed: string }; install: { result: string; at: string }; desktop: "ready" | "login" | ""; ports: string[]; dropped: string[];
};

export type GuestHello = { kind: "hello"; package: string; status: number };

export type MachineState = {
  state: "stopped" | "starting" | "running" | "stopping" | "crashed";
  pid: number | null; startedAt: number | null; exit: { code: number | null; reason: string } | null;
  guest: { hello: GuestHello | null; status: GuestStatus | null };
};

/** Whether QEMU can use this computer's hypervisor (bx/bxtryapp/commands/HostCheck.bx); fix is "" when it can. */
export type HostCheck = { hypervisor: boolean; accelerator: "kvm" | "hvf" | "whpx" | "tcg"; fix: string };

export type LaunchPlan = { program: string; accelerator: string; gpu: string; credential: string; workDir: string };

const inTauri = "__TAURI_INTERNALS__" in window;

/** Runs a core command. `input` is sent as a JSON object. */
export async function bx<T>(command: string, input: object = {}): Promise<Envelope<T>> {
  const json = JSON.stringify(input);
  const answer = inTauri ? await invoke<string>("bx", { command, json }) : await demo.bx(command, json);
  return JSON.parse(answer) as Envelope<T>;
}

export const api = {
  version: () => bx<VersionData>("version"),
  settings: () => bx<Settings>("settings get"),
  saveSettings: (values: Partial<Settings>) => bx<Settings>("settings save", values),

  /** Whether QEMU can use this computer's hypervisor, and the fix when it cannot. */
  hostCheck: async (): Promise<Envelope<HostCheck>> => JSON.parse(inTauri ? await invoke<string>("host_check") : await demo.hostCheck()),

  /** Starts the machine; the envelope is the core's launch plan, with its warnings or the reason it cannot start. */
  start: async (): Promise<Envelope<LaunchPlan>> => JSON.parse(inTauri ? await invoke<string>("machine_start") : await demo.start()),
  stop: (force = false): Promise<void> => (inTauri ? invoke("machine_stop", { force }) : demo.stop(force)),
  state: (): Promise<MachineState> => (inTauri ? invoke<MachineState>("machine_state") : demo.state()),

  /** Calls back on every state change. */
  onState: (callback: (state: MachineState) => void) =>
    inTauri ? listen<MachineState>("machine://state", (e) => callback(e.payload)) : demo.onState(callback),

  /** Asks for a disk image file. */
  pickImage: async (): Promise<string | null> =>
    inTauri ? ((await open({ multiple: false, directory: false, filters: [{ name: "BxOS image", extensions: ["img", "raw", "qcow2"] }] })) as string | null) : demo.pick("/home/sam/Downloads/bxos-try-x86_64.img"),

  /** Asks for a folder to share with BxOS. */
  pickFolder: async (): Promise<string | null> =>
    inTauri ? ((await open({ multiple: false, directory: true })) as string | null) : demo.pick("/home/sam/Projects"),
};
