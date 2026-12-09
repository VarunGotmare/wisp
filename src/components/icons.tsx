// Phosphor regular icons; the filled drawing marks the selected item.
import {
  AppWindowIcon,
  AsteriskIcon,
  CalculatorIcon,
  EyedropperIcon,
  FileIcon,
  FilePdfIcon,
  FolderIcon,
  GlobeIcon,
  PowerIcon,
  SquaresFourIcon,
  type Icon,
} from "@phosphor-icons/react";
import type { ResultItem, Scope } from "../lib/types";

export const SCOPE_ICONS: Record<Scope, Icon> = {
  all: AsteriskIcon,
  apps: SquaresFourIcon,
  files: FileIcon,
  commands: PowerIcon,
  color: EyedropperIcon,
};

/** Category (colour), section heading, kind word and icon for a row. */
export function describe(item: ResultItem): { cat: string; section: string; code: string; icon: Icon } {
  switch (item.kind) {
    case "app":
      return { cat: "app", section: "Applications", code: "App", icon: AppWindowIcon };
    case "calc":
      return { cat: "calc", section: "Calculator", code: "Calc", icon: CalculatorIcon };
    case "system":
      return { cat: "sys", section: "Commands", code: "System", icon: PowerIcon };
    case "web":
      return { cat: "web", section: "Web", code: "Web", icon: GlobeIcon };
    case "file": {
      const ext = /\.([a-z0-9]{1,4})$/i.exec(item.title)?.[1]?.toUpperCase();
      return { cat: "file", section: "Files", code: ext ?? "File", icon: ext === "PDF" ? FilePdfIcon : FileIcon };
    }
    case "folder":
      return { cat: "file", section: "Files", code: "Folder", icon: FolderIcon };
    case "color":
      return { cat: "color", section: "Colour", code: "Colour", icon: EyedropperIcon };
    case "picker":
      return { cat: "color", section: "Commands", code: "Colour", icon: EyedropperIcon };
    case "scope": {
      const scope = item.action.type === "scope" ? item.action.scope : "all";
      return { cat: "cmd", section: "Scopes", code: "Command", icon: SCOPE_ICONS[scope] };
    }
  }
}

/** The real app icon if cached, otherwise a Phosphor icon on a soft tile. */
export function ResultIcon({ item, selected }: { item: ResultItem; selected: boolean }) {
  const { cat, icon: Glyph } = describe(item);
  // A colour result shows its own colour.
  if (item.action.type === "showColor") {
    return <span className="wisp-well wisp-well--swatch" style={{ background: item.action.hex }} aria-hidden="true" />;
  }
  return (
    <span className={`wisp-well c-${cat}`} aria-hidden="true">
      {item.icon ? (
        <img src={item.icon} alt="" draggable={false} />
      ) : (
        <Glyph size={18} weight={selected ? "fill" : "regular"} />
      )}
    </span>
  );
}
