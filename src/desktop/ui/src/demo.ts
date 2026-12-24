// The demo backend: answers in a browser with the app's shapes, so the screens work without Tauri. The machine is pretend: it starts,
// says hello, reports, and stops on a timer.
import type { GuestStatus, MachineState, Settings } from "./api";

const VERSION = "0.1.0";
const KEY = "try-bxos-demo-settings";
const DEFAULTS: Settings = { schema: 1, image: "", cpus: 4, memoryMb: 4096, gpu: "virgl", ssh: false, sshPort: 2222, sharedFolder: "" };

let machine: MachineState = { state: "stopped", pid: null, startedAt: null, exit: null, guest: { hello: null, status: null } };
const listeners: ((s: MachineState) => void)[] = [];
const timers: number[] = [];

function envelope(command: string, ok: boolean, exit: number, data: object, warnings: string[] = [], error?: string) {
  return JSON.stringify({ schema: 1, command, version: VERSION, ok, exit, data, warnings, ...(error ? { error } : {}) });
}

function settings(): Settings {
  return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
}

function set(change: Partial<MachineState>) {
  machine = { ...machine, ...change };
  listeners.forEach((l) => l(machine));
}

function later(ms: number, f: () => void) {
  timers.push(window.setTimeout(f, ms));
}

const REPORT: GuestStatus = {
  kind: "status", bxos: "1.0.0-snapshot", package: "1.0.1-1", image: "1.0.0", snapshot: "2026-12-23", edition: "try", arch: "x86_64",
  kernel: { running: "6.18.2-arch1-1", installed: "6.18.2-arch1-1" }, install: { result: "none", at: "" }, desktop: "ready",
  ports: ["status", "clipboard", "display", "timezone"], dropped: [],
};

export const demo = {
  async bx(command: string, json: string): Promise<string> {
    switch (command) {
      case "version":
        return envelope(command, true, 0, { version: VERSION });
      case "settings get":
        return envelope(command, true, 0, settings());
      case "settings save": {
        const next = { ...settings(), ...JSON.parse(json || "{}") };
        if (next.cpus < 1 || next.cpus > 64) return envelope(command, false, 2, {}, [], "cpus must be a whole number from 1 to 64");
        localStorage.setItem(KEY, JSON.stringify(next));
        return envelope(command, true, 0, next);
      }
      default:
        return envelope(command, false, 2, {}, [], `Unknown command: ${command}`);
    }
  },

  async hostCheck(): Promise<string> {
    // ?tcg in the address shows the screen of a computer without a hypervisor
    const tcg = new URLSearchParams(location.search).has("tcg");
    const fix = tcg ? "KVM is not available, so BxOS runs much slower: join the kvm group (sudo usermod -aG kvm $USER), then log out and in again; check that virtualization is on in the firmware settings" : "";
    return envelope("host check", true, 0, { hypervisor: !tcg, accelerator: tcg ? "tcg" : "kvm", fix });
  },

  async start(): Promise<string> {
    const s = settings();
    if (!s.image) return envelope("launch plan", false, 4, {}, [], "Choose a BxOS image in Settings");
    set({ state: "starting", pid: 4242, startedAt: Date.now(), exit: null, guest: { hello: null, status: null } });
    later(1200, () => set({ state: "running" }));
    later(2600, () => set({ guest: { hello: { kind: "hello", package: "1.0.1-1", status: 1 }, status: null } }));
    later(4200, () => set({ guest: { hello: machine.guest.hello, status: REPORT } }));
    const warnings = s.gpu === "virgl" ? [] : ["3D acceleration (virgl) needs a Linux host for now; using the CPU"];
    return envelope("launch plan", true, 0, { program: "qemu-system-x86_64", accelerator: "kvm", gpu: s.gpu, credential: "host=linux", workDir: "" }, warnings);
  },

  async stop(force: boolean): Promise<void> {
    timers.splice(0).forEach((t) => clearTimeout(t));
    set({ state: "stopping" });
    later(force ? 300 : 1600, () => set({ state: "stopped", pid: null, exit: { code: 0, reason: force ? "host-qmp-quit" : "guest-shutdown" } }));
  },

  async state(): Promise<MachineState> {
    return machine;
  },

  async onState(callback: (s: MachineState) => void): Promise<() => void> {
    listeners.push(callback);
    return () => listeners.splice(listeners.indexOf(callback), 1);
  },

  async pick(example: string): Promise<string | null> {
    return example;
  },
};
