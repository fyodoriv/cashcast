import { friendlyDates } from "../../../format";
import type { Weekly as WeeklyData } from "../../../types";
import { Block, Lines } from "../../reportParts";
import { Answer, Fold } from "./parts";

const EMPTY = "How it was checked has no note yet. The weekly run lists the checks it ran (key checked).";

export function CheckedSection({ data }: { data: WeeklyData }) {
  const items = data.notes.checked;
  return (
    <Block id="checked" title="How the review was checked">
      {items.length === 0 ? (
        <Answer mark="look">{EMPTY}</Answer>
      ) : (
        <>
          <Answer mark="fine">
            {items.length} {items.length === 1 ? "check" : "checks"} ran.
          </Answer>
          <Fold summary={`${items.length} ${items.length === 1 ? "check ran" : "checks ran"}: show them`}>
            <Lines items={items.map(friendlyDates)} empty={EMPTY} />
          </Fold>
        </>
      )}
    </Block>
  );
}
