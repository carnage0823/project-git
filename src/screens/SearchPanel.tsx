import * as api from "../api";
import type { Overview, Verdict } from "../api";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { CommitList } from "../ui/CommitList";
import { Empty, Section } from "../ui/Section";
import { useLoad } from "../useLoad";
import { count } from "../words";

const answers: { verdict: Verdict; name: string }[] = [
  { verdict: "works", name: "It works" },
  { verdict: "broken", name: "It's broken" },
  { verdict: "skip", name: "Can't tell" },
];

/** Guides someone to the commit that broke something. */
export function SearchPanel({ project }: { project: Overview }) {
  const { propose, busy } = useStore();
  const { value, error } = useLoad(`${project.folder}\n${project.readAt}`, () =>
    api.readSearch(project.folder),
  );
  return (
    <Section
      title="Finding what broke it"
      aside={
        <Button onClick={() => propose({ type: "cancelUnfinished" })} disabled={busy}>
          {value?.found ? "Finish and return" : "Stop and return"}
        </Button>
      }
    >
      {error ? (
        <Empty>{error.message}</Empty>
      ) : !value ? (
        <Empty>Loading…</Empty>
      ) : value.found ? (
        <>
          <p className="px-4 py-3 text-sm">
            Found it. According to your answers, this commit broke it:
          </p>
          <div className="border-t border-line">
            <CommitList folder={project.folder} commits={[value.found]} />
          </div>
        </>
      ) : value.stuck ? (
        <Empty>
          Every version that is left was skipped, so the cause can't be narrowed down further.
        </Empty>
      ) : (
        <div className="space-y-3 p-4 text-sm">
          <p>Your files now show the version “{value.trying.message}”. Try it. Does it work?</p>
          <div className="flex flex-wrap gap-2">
            {answers.map(({ verdict, name }) => (
              <Button
                key={verdict}
                look={verdict === "skip" ? "quiet" : "secondary"}
                onClick={() => propose({ type: "answerSearch", verdict })}
                disabled={busy}
              >
                {name}
              </Button>
            ))}
          </div>
          <p className="text-muted">
            {value.stepsLeft > 0
              ? `About ${count(value.stepsLeft, "more version")} to try after this one.`
              : "This may be the last one."}
          </p>
        </div>
      )}
    </Section>
  );
}
