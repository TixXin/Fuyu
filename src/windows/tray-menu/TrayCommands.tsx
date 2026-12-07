import { Play } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { TrayCardProps } from "./types";

type CommandProps = Pick<TrayCardProps, "data" | "handlers">;

export function TrayCommandRows({ data, handlers }: CommandProps) {
  return data.state.commands.map((command) => (
    <button
      key={command.id}
      type="button"
      className="tray-card__menu-row tray-card__command"
      data-plugin-command={command.id}
      title={command.name}
      onClick={() => handlers.onAction("command", command.id)}
    >
      <Play size={16} aria-hidden="true" />
      <span>{command.name}</span>
    </button>
  ));
}

export function TrayCommands(props: CommandProps) {
  const text = useTranslation().trayMenu;
  if (props.data.state.commands.length === 0) return null;
  return (
    <div className="tray-card__menu" role="group" aria-label={text.pluginCommands}>
      <TrayCommandRows {...props} />
    </div>
  );
}
