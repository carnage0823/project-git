import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

// jsdom has no colour-scheme support.
window.matchMedia = vi.fn().mockReturnValue({ matches: false });

afterEach(cleanup);
