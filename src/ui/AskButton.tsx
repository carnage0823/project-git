import { Sparkles } from "lucide-react";
import type { About } from "../api";
import { useStore } from "../store";
import { Button } from "./Button";

type Props = { about: About; question: string; children: string };

/** Opens the assistant with a question. Hidden until the person has chosen who answers. */
export function AskButton({ about, question, children }: Props) {
  const { keys, talker, ask } = useStore();
  if (talker === "key" && !keys.chosen) return null;
  return (
    <Button look="quiet" onClick={() => ask(about, question)}>
      <Sparkles aria-hidden className="size-4" />
      {children}
    </Button>
  );
}
