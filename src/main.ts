import { mount } from "svelte";
import { invoke } from "@tauri-apps/api/core";

// Send UI errors to the terminal, where they are easy to see.
function report(level: string, value: unknown) {
  const message = value instanceof Error ? `${value.message}\n${value.stack ?? ""}` : String(value);
  invoke("ui_log", { level, message }).catch(() => {});
}
window.addEventListener("error", (e) => report("error", e.error ?? e.message));
window.addEventListener("unhandledrejection", (e) => report("rejection", e.reason));
const consoleError = console.error.bind(console);
console.error = (...args: unknown[]) => {
  consoleError(...args);
  report("console", args.map((a) => (a instanceof Error ? `${a.message}\n${a.stack}` : String(a))).join(" "));
};
import "./app.css";
import App from "./App.svelte";
import { i18n } from "./lib/i18n.svelte";

// The interface waits for its language's strings (a moment, from the bundle).
void i18n.start().finally(() => mount(App, { target: document.getElementById("app")! }));

// Debug builds: scripted QA walk-through when FEUILLET_SMOKE is set.
invoke<string | null>("smoke_mode")
  .then(async (mode) => {
    if (mode) (await import("./lib/smoke")).runSmoke(mode, report);
  })
  .catch(() => {});
