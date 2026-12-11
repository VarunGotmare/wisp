// The power menu that the footer's power button folds open: lock, sleep, sign
// out, restart, shut down and, apart from those, quit Wisp. Sign out, restart and
// shut down ask once more before they run.
import {
  ArrowClockwiseIcon,
  LockSimpleIcon,
  MoonIcon,
  PowerIcon,
  SignOutIcon,
  XCircleIcon,
  type Icon,
} from "@phosphor-icons/react";
import { useState } from "react";
import { api } from "../lib/api";
import type { PowerAction } from "../lib/types";

interface Item {
  action: PowerAction;
  label: string;
  icon: Icon;
  /** Needs a second click. */
  confirm?: boolean;
}

const ITEMS: Item[] = [
  { action: "lock", label: "Lock", icon: LockSimpleIcon },
  { action: "sleep", label: "Sleep", icon: MoonIcon },
  { action: "sign-out", label: "Sign out", icon: SignOutIcon, confirm: true },
  { action: "restart", label: "Restart", icon: ArrowClockwiseIcon, confirm: true },
  { action: "shut-down", label: "Shut down", icon: PowerIcon, confirm: true },
];

export function PowerMenu({ onProblem }: { onProblem: (problem: string | null) => void }) {
  const [armed, setArmed] = useState<PowerAction | null>(null);

  const run = (item: Item) => {
    if (item.confirm && armed !== item.action) return setArmed(item.action);
    setArmed(null);
    onProblem(null);
    void api.flyoutHide();
    api.powerAction(item.action).catch((e) => onProblem(String(e)));
  };

  return (
    <div className="power-menu" role="menu" aria-label="Power">
      {ITEMS.map((item) => {
        const asking = armed === item.action;
        return (
          <button
            key={item.action}
            role="menuitem"
            className={`pm-item${asking ? " asking" : ""}`}
            onClick={() => run(item)}
            onBlur={() => asking && setArmed(null)}
          >
            <item.icon weight={asking ? "bold" : "regular"} />
            <span>{asking ? `${item.label}?` : item.label}</span>
            {asking && <em>Click again</em>}
          </button>
        );
      })}
      <hr />
      <button role="menuitem" className="pm-item" onClick={() => api.quit()}>
        <XCircleIcon />
        <span>Quit Wisp</span>
      </button>
    </div>
  );
}
