import { bigChecks, weeklyData } from "../src/test/weeklyTopFixture";
import type { Weekly } from "../src/types";

/** A synthetic Weekly report of real size: 32 checks (30 pass), actions, notes and every data section. */
export function realSizeReport(): Weekly {
  const months = ["2026-01", "2026-02", "2026-03", "2026-04", "2026-05", "2026-06"];
  return weeklyData(bigChecks(), {
    notes: {
      today: ["Pay the Test Card in full from Test Chequing.", "Check the rent site shows the payment as passed."],
      restOfWeek: ["Read the Test Broker balance on Friday.", "Top up Test Savings after payday."],
      changed: ["Test Card balance fell by half.", "Two rows were joined as one transfer.", "Coverage rose to 99.9 %.", "The forecast low moved to March."],
      improvements: ["The category check now names each pair.", "The weekly reads two banks at once.", "Folds hold the passed checks.", "Cards list what is open."],
      checked: ["Every bank balance was read on its site.", "Forecast ran from the saved opening balance."],
      asks: [
        { title: "Approve the savings move", steps: ["Open the bank site.", "Move the amount in the plan.", "Tell the agent it is done."] },
        { title: "Decide the pairs", steps: ["Open Fix categories.", "Decide each pair."] },
      ],
    },
    actions: {
      asOf: "2026-01-04",
      stale: false,
      rows: [
        { when: "Today", action: "Move $400 from Test Savings to Test Chequing", why: "Rent leaves on the 5th and the chequing balance is $380 short.", planB: "Use the Test Card for groceries until payday." },
        { when: "Today", action: "Pay the Test Card statement in full", why: "Paying in full avoids interest and keeps the cash back.", planB: "Pay the minimum and the rest on Monday." },
        { when: "Today", action: "Record the Test Broker balance", why: "The weekly needs one live read per account.", planB: "Use the last read and say so." },
        { when: "Friday", action: "Buy the planned index units", why: "The five-day check passes on Thursday.", planB: "Wait one week." },
        { when: "Friday", action: "Move $200 to the tax account", why: "The tax plan sets aside a fixed part of each payday.", planB: "Move it on Monday." },
        { when: "Next Monday", action: "Renew the Test Card offer", why: "The offer ends on the 12th.", planB: "Let it lapse; the fee is waived." },
        { when: "Next Tuesday", action: "Send the form to the broker", why: "The broker needs it before the 15th.", planB: "Call the broker." },
      ],
    },
    transfers: {
      rows: [
        { kind: "move", from: "Test Savings", to: "Test Chequing", amount: "$400", by: "2026-01-04", why: "holds $500 above the keep" },
        { kind: "payment", from: "Test Chequing", to: "Test Card", amount: "$1,200.00", by: "2026-01-05", why: "pay the statement in full" },
      ],
    },
    moneywiz: {
      accounts: 6,
      toAdd: 3,
      coverage: { percent: 99.9, since: "2025-12-01" },
      rows: ["Test Chequing", "Test Savings", "Test Card", "Test Broker", "Test Wallet", "Test Cash"].map((a, i) => ({
        account: a,
        moneywiz: "1,200.50",
        bank: i === 0 ? "1,000.00" : "1,200.50",
        difference: i === 0 ? "200.50" : "0.00",
        off: i === 0,
        lastDay: "2026-01-03",
        note: "",
      })),
    },
    budgets: {
      headers: ["Budget", "Check"],
      rows: [["Test Fun", "counts every row"], ["Test Gifts", "no category ticked"]],
      summary: "1 of 2 budgets count every row of their categories.",
      notes: ["Test Gifts: no category is ticked."],
    },
    forecast: {
      rows: months.map((m, i) => ({ month: m, net: 500 + i * 50, toInvest: 300, end: 5000 + i * 400 })),
      low: { month: "2026-03", end: 4200 },
      floor: 3000,
      accuracy: null,
      investToday: 1500,
      total: 4200,
      by: "2026-06",
    },
    fiveDay: {
      allVerified: false,
      rows: ["Test TFSA", "Test RRSP", "Test Cash"].map((a, i) => ({
        account: a,
        holdings: "2026-01-02",
        balance: "2026-01-03",
        orders: "2026-01-03",
        status: i === 1 ? "Not verified" : "Verified",
        cause: i === 1 ? "holdings are older than 5 days" : "",
      })),
    },
    holds: [{ title: "Held item", text: "Wait for the broker quote before buying." }],
    calendar: [1, 2, 3, 4].map((n) => ({ by: `2026-01-${10 + n}`, title: `Step ${n}`, action: "Do the step", why: "Because the plan says so.", planB: "Do it next week.", done: n === 1 })),
    tasks: [1, 2, 3, 4, 5, 6].map((n) => ({ id: `t${n}`, title: `Task ${n}`, due: "2026-01-09", risk: "read" })),
  } as never);
}
