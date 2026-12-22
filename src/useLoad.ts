import { useEffect, useState } from "react";
import { type AppError, toAppError } from "./api";

type Loaded<T> = { value: T | null; error: AppError | null };

/**
 * Loads something whenever `key` changes, ignoring answers that arrive too late.
 * The previous value stays on screen meanwhile, so live updates don't flicker.
 */
export function useLoad<T>(key: string, load: () => Promise<T>): Loaded<T> {
  const [state, setState] = useState<Loaded<T>>({ value: null, error: null });
  useEffect(() => {
    let current = true;
    load().then(
      (value) => current && setState({ value, error: null }),
      (error) => current && setState({ value: null, error: toAppError(error) }),
    );
    return () => {
      current = false;
    };
    // `key` stands for everything that `load` depends on.
  }, [key]);
  return state;
}
