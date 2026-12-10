import { Component, type ReactNode } from "react";
import { reportSlotError } from "../../features/plugin-kernel/slots";

interface Props {
  layoutId: string;
  itemId: string;
  owner: string;
  external: boolean;
  onCrash: (layoutId: string, owner: string, error: unknown) => void;
  children: ReactNode;
}

interface State {
  failed: boolean;
}

export class SettingsLayoutBoundary extends Component<Props, State> {
  state: State = { failed: false };

  static getDerivedStateFromError(): State {
    return { failed: true };
  }

  componentDidCatch(error: unknown) {
    reportSlotError({
      slot: "settings.layout/v1",
      id: this.props.itemId,
      owner: this.props.owner,
      external: this.props.external,
      error,
    });
    this.props.onCrash(this.props.layoutId, this.props.owner, error);
  }

  render() {
    return this.state.failed ? null : this.props.children;
  }
}
