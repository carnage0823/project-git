import { Sparkles } from "lucide-react";
import type { About } from "../api";
import { useStore } from "../store";
import { Button } from "./Button";

type Props = {
  about: About;
  question: string;
  /** For an agent, if it has to be asked in another way. */
  agentQuestion?: string;
  /** Also shown before the person has chosen who answers. The assistant then asks. */
  always?: boolean;
  children: string;
};

/** Opens the assistant with a question. */
export function AskButton({ about, question, agentQuestion, always, children }: Props) {
  const { keys, talker, ask } = useStore();
  if (!always && talker === "key" && !keys.chosen) return null;
  return (
    <Button look="quiet" onClick={() => ask(about, question, agentQuestion)}>
      <Sparkles aria-hidden className="size-4" />
      {children}
    </Button>
  );
}
