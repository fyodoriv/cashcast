// One CDP session for one tab of ours, and one for each frame of it that Chrome
// runs in its own process.
//
// Lifecycle: the sessions belong to the tab and end with it.

import type { CDPSession, Page } from "playwright-core";

export async function onTabSessions(page: Page, setup: (cdp: CDPSession) => Promise<void>) {
  const attached = new Set<unknown>();
  await setup(await page.context().newCDPSession(page));
  page.on("framenavigated", (frame) => {
    if (frame === page.mainFrame() || attached.has(frame)) return;
    attached.add(frame);
    // A frame in the tab's own process has no session: the tab's covers it.
    void page.context().newCDPSession(frame).then(setup).catch(() => attached.delete(frame));
  });
}
