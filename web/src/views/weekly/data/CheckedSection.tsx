import { friendlyDates } from "../../../format";
import type { Weekly as WeeklyData } from "../../../types";
import { Block, Lines } from "../../reportParts";
import { Answer, Fold } from "./parts";

const EMPTY = "The weekly review has no checks to list yet.";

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
