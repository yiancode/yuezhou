/**
 * [INPUT]: depends on mount from "nsh", Window from "nsh/desktop", SipShell from ./src/components/SipShell
 * [OUTPUT]: mounts the native desktop application window titled from src/brand.ts
 * [POS]: Application entry module referenced by nsh.json
 * [PROTOCOL]: Update this header on change, then check GEMINI.md
 */
import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { platform } from "os";
import { SipShell } from "./src/components/SipShell";
import { BRAND } from "./src/brand";

const isWindows = platform() === "windows";

mount(() => (
  <Window
    id="main"
    title={BRAND.windowTitle}
    defaultSize={{ width: 1380, height: 860 }}
    minSize={{ width: 980, height: 640 }}
    titleBar={isWindows ? { style: "default" } : { style: "hidden", height: 36 }}
  >
    <SipShell />
  </Window>
));
