import { dayLabel } from "../../../format";
import type { PlanTask, Weekly as WeeklyData } from "../../../types";
import { Block } from "../../reportParts";
import { Answer, type Col, DataTable } from "./parts";

/** What a task does, in words: people read these, never the ids. */
const KIND: Record<string, string> = {
  read: "Look only",
  settings: "Changes a setting",
  money: "Moves money",
};

export function OpenItemsSection({ data }: { data: WeeklyData }) {
  const asks = data.notes.asks;
  const today = data.today;
  const tasks = [...data.tasks].sort((a, b) => (a.due ?? "9999").localeCompare(b.due ?? "9999"));
  const count = asks.length + tasks.length;
  const cols: Col<PlanTask>[] = [
    { key: "due", label: "Due", text: (t) => (t.due ? dayLabel(t.due) : "—") },
    { key: "task", label: "Task", text: (t) => t.title, keep: true },
    { key: "kind", label: "Kind", text: (t) => KIND[t.risk] ?? "Other" },
  ];
  return (
    <Block id="open" title="Open items with steps">
      <Answer mark={count === 0 ? "fine" : "look"}>
        {count === 0 ? "No open item." : `${count} to do: ${asks.length} with steps, ${tasks.length} on the task list.`}
      </Answer>
      {asks.map((a) => (
        <div key={a.title} className="ask">
          <h4>{a.title}</h4>
          <ol>
            {a.steps.map((s) => (
              <li key={s}>{s}</li>
            ))}
          </ol>
        </div>
      ))}
      {tasks.length > 0 && (
        <DataTable
          rows={tasks}
          cols={cols}
          max={3}
          label="Open tasks"
          rowKey={(t) => t.id}
          need={(t) => t.due != null && t.due <= today}
          keepOrder
          more={(n) => `Show ${n} more, none due yet`}
        />
      )}
    </Block>
  );
}
