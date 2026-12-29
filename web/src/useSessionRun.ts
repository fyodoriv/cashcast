import { useEffect, useState } from "react";
import { token } from "./api";

export type SessionRun = {
  generation?: string;
  revision?: string;
  stage: string;
  done: string[];
  failed: string[];
  running: boolean;
};

// Only poll while this person's review is mounted. A pending request never
// inherits another person's results. null means the first read is in flight.
export function useSessionRun(user?: string): SessionRun | null | undefined {
  const [read, setRead] = useState<{ user: string; run?: SessionRun }>();
  useEffect(() => {
    if (!user) return;
    const controller = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      let run: SessionRun | undefined;
      try {
        const res = await fetch(`/api/session-run?user=${encodeURIComponent(user)}`, {
          headers: { "X-Cashcast-Token": token() },
          cache: "no-store",
          signal: controller.signal,
        });
        if (!res.ok) throw new Error();
        run = (await res.json()) ?? undefined;
      } catch {
        run = { running: false, stage: "", done: [], failed: ["Session progress unavailable"] };
      }
      if (controller.signal.aborted) return;
      setRead({ user, run });
      timer = setTimeout(poll, run?.running ? 1200 : 5000);
    };
    void poll();
    return () => {
      controller.abort();
      clearTimeout(timer);
    };
  }, [user]);
  return !user ? undefined : read?.user === user ? read.run : null;
}
