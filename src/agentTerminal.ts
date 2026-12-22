import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { create } from "zustand";
import * as api from "./api";
import type { AgentProgram } from "./api";
import { holds, landed, textBox } from "./agentScreen";

/** Agents keep running, with their screen, while the panel is closed or shows something else. */
type Running = {
  terminal: Terminal;
  fit: FitAddon;
  element: HTMLElement;
  /** Null until it has started. */
  id: number | null;
  /** To be typed in once it has started. */
  waiting?: string;
};

const running = new Map<string, Running>();

type AgentState = "running" | "ended";

export const useAgentStates = create<Record<string, AgentState>>()(() => ({}));

export const agentKey = (program: AgentProgram, folder: string) => `${program}\n${folder}`;

const setState = (key: string, state: AgentState) => useAgentStates.setState({ [key]: state });

export async function startAgent(
  place: HTMLElement,
  program: AgentProgram,
  folder: string,
  resume: boolean,
  /** Sent as soon as it has started. */
  question?: string,
) {
  const key = agentKey(program, folder);
  forget(key);
  const terminal = new Terminal({
    fontFamily: 'ui-monospace, Menlo, Consolas, "DejaVu Sans Mono", monospace',
    fontSize: 12,
    scrollback: 5000,
    screenReaderMode: true,
    // Agents pick colours for a dark screen unless told otherwise.
    theme: { background: "#17181b", foreground: "#ececee", cursor: "#a5b1ff" },
    minimumContrastRatio: 4.5,
    // Text in a project could contain a link that misleads.
    linkHandler: { activate: () => {} },
  });
  const fit = new FitAddon();
  terminal.loadAddon(fit);
  const element = document.createElement("div");
  element.className = "h-full";
  const item: Running = { terminal, fit, element, id: null };
  running.set(key, item);
  place.replaceChildren(element);
  terminal.open(element);
  fit.fit();
  // Tab belongs to the agent, so there has to be another way out for the keyboard.
  terminal.attachCustomKeyEventHandler((event) => event.key !== "F6");

  let ended = false;
  const size = () => ({ rows: terminal.rows, cols: terminal.cols });
  const started = size();
  setState(key, "running");
  try {
    const id = await api.startAgent(
      folder,
      program,
      resume,
      question && tidy(question),
      started,
      (bytes) => {
        if (bytes.byteLength > 0) return terminal.write(new Uint8Array(bytes));
        ended = true;
        item.id = null;
        if (running.get(key) === item) setState(key, "ended");
      },
    );
    if (ended) return;
    item.id = id;
    // Sending fails only if it has just ended, which arrives above.
    terminal.onData((text) => {
      if (!ended) void api.typeToAgent(id, text).catch(() => {});
    });
    terminal.onResize((to) => {
      if (!ended) void api.resizeAgent(id, { rows: to.rows, cols: to.cols }).catch(() => {});
    });
    if (terminal.rows !== started.rows || terminal.cols !== started.cols) {
      void api.resizeAgent(id, size()).catch(() => {});
    }
    if (item.waiting) void deliver(item, item.waiting);
    terminal.focus();
  } catch (error) {
    forget(key);
    throw error;
  }
}

function forget(key: string) {
  running.get(key)?.terminal.dispose();
  running.delete(key);
  useAgentStates.setState(
    Object.fromEntries(Object.entries(useAgentStates.getState()).filter(([name]) => name !== key)),
    true,
  );
}

/** Puts a running agent's screen in place, and keeps it the right size. */
export function showAgent(place: HTMLElement, key: string) {
  const fit = () => {
    if (place.clientWidth > 0 && place.clientHeight > 0) running.get(key)?.fit.fit();
  };
  const item = running.get(key);
  if (item) place.replaceChildren(item.element);
  fit();
  const observer = new ResizeObserver(fit);
  observer.observe(place);
  return () => {
    observer.disconnect();
    place.replaceChildren();
  };
}

export async function stopAgent(key: string) {
  const id = running.get(key)?.id;
  if (id != null) await api.stopAgent(id);
}

/** A file name could contain characters that count as key presses. */
const tidy = (text: string) => text.replace(/[\u0000-\u001f\u007f-\u009f]/g, " ");

const readBox = ({ terminal }: Running) => {
  const { active } = terminal.buffer;
  const line = (_: unknown, row: number) =>
    active.getLine(active.baseY + row)?.translateToString(true) ?? "";
  return textBox(Array.from({ length: terminal.rows }, line));
};

const LOOKS = 30;

/** Types a question, and sends it if it lands in an empty text box. Otherwise the person does. */
async function deliver(item: Running, text: string) {
  const before = readBox(item);
  // It is still there from an earlier press.
  if (holds(before, text)) return;
  item.terminal.paste(text);
  for (let look = 0; look < LOOKS; look++) {
    await new Promise((resolve) => setTimeout(resolve, 100));
    if (item.id === null) return;
    if (landed(text, before, readBox(item))) {
      return api.typeToAgent(item.id, "\r").catch(() => {});
    }
  }
}

export function suggestToAgent(key: string, text: string) {
  const item = running.get(key);
  if (!item) return;
  if (item.id === null) item.waiting = tidy(text);
  else void deliver(item, tidy(text));
  item.terminal.focus();
}
