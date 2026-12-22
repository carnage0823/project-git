import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

// jsdom has no colour-scheme support.
window.matchMedia = vi.fn().mockReturnValue({ matches: false });

vi.stubGlobal(
  "ResizeObserver",
  class {
    observe() {}
    disconnect() {}
  },
);

// jsdom cannot measure text, which a terminal needs.
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit() {}
  },
}));
vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    rows = 24;
    cols = 60;
    private typed?: (text: string) => void;
    loadAddon() {}
    open() {}
    private lines: string[] = [];
    buffer = {
      active: {
        baseY: 0,
        getLine: (row: number) => ({ translateToString: () => this.lines[row] ?? "" }),
      },
    };
    /** Each text replaces the whole screen. */
    write(bytes: Uint8Array) {
      this.lines = new TextDecoder().decode(bytes).split("\n");
    }
    focus() {}
    dispose() {}
    attachCustomKeyEventHandler() {}
    onResize() {}
    onData(typed: (text: string) => void) {
      this.typed = typed;
    }
    paste(text: string) {
      this.typed?.(text);
    }
  },
}));

afterEach(cleanup);
