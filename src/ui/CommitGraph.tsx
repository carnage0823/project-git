import type { Commit } from "../api";

/** One commit's place in the graph. Columns count from the left. */
export type GraphRow = {
  column: number;
  /** Lines from the top edge to the middle or bottom, as [from, to] columns. */
  above: [number, number][];
  below: [number, number][];
};

const COLUMN = 14;
const MAX_COLUMNS = 8;
const colors = ["var(--accent)", "var(--good)", "var(--caution)", "var(--danger)", "var(--muted)"];

/** Gives each line of work its own column. Expects children before their parents. */
export function layOut(commits: Pick<Commit, "id" | "parents">[]): GraphRow[] {
  // The commit that each column is waiting for.
  let lanes: (string | null)[] = [];
  return commits.map(({ id, parents }) => {
    let column = lanes.indexOf(id);
    if (column === -1) {
      column = lanes.indexOf(null);
      if (column === -1) column = lanes.length;
    }
    const above: [number, number][] = [];
    lanes.forEach((waiting, lane) => {
      if (waiting !== null) above.push([lane, waiting === id ? column : lane]);
    });

    const next = lanes.map((waiting) => (waiting === id ? null : waiting));
    const below: [number, number][] = [];
    next.forEach((waiting, lane) => waiting !== null && below.push([lane, lane]));
    parents.forEach((parent, index) => {
      let lane = next.indexOf(parent);
      // The main line stays in its column, even if another line further right awaits the same
      // commit. The two then join when that commit is reached.
      if (index === 0 && (lane === -1 || lane > column)) {
        lane = column;
        next[lane] = parent;
      } else if (lane === -1) {
        lane = next.indexOf(null);
        if (lane === -1) lane = next.length;
        next[lane] = parent;
      }
      below.push([column, lane]);
    });
    while (next.at(-1) === null) next.pop();
    lanes = next;
    return { column, above, below };
  });
}

export const graphWidth = (rows: GraphRow[]) =>
  Math.min(
    MAX_COLUMNS,
    Math.max(
      1,
      ...rows.flatMap((row) => [row.column, ...row.below.map(([, to]) => to)]).map((c) => c + 1),
    ),
  ) * COLUMN;

const x = (column: number) => column * COLUMN + COLUMN / 2;
const color = (column: number) => colors[column % colors.length];

export function CommitGraph({ row, width }: { row: GraphRow; width: number }) {
  const line = ([from, to]: [number, number], top: number) => (
    <line
      key={`${top}-${from}-${to}`}
      x1={x(from)}
      x2={x(to)}
      y1={`${top}%`}
      y2={`${top + 50}%`}
      stroke={color(Math.max(from, to))}
      strokeWidth={2}
    />
  );
  return (
    // Taken out of the layout, so that the text alone decides how tall the row is.
    <span aria-hidden style={{ width }} className="relative shrink-0">
      <svg className="absolute inset-0 size-full">
        {row.above.map((points) => line(points, 0))}
        {row.below.map((points) => line(points, 50))}
        <circle cx={x(row.column)} cy="50%" r={4.5} fill={color(row.column)} />
      </svg>
    </span>
  );
}
