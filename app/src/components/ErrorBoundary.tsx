import { Component, type ReactNode } from "react";

import { inTauri, ipc } from "../ipc/client";
import { StatusIcon } from "./primitives";

interface State {
  error: Error | null;
}

/** Per-screen error state (spec/01 §4, spec/09 §9). */
export class ErrorBoundary extends Component<{ screen: string; children: ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error) {
    if (inTauri())
      ipc
        .log("error", `${this.props.screen} screen: ${error.stack ?? error.message}`)
        .catch(() => {});
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="error-state" role="alert">
        <StatusIcon status="failed" size={24} />
        <h2>The {this.props.screen} screen hit an error</h2>
        <p className="mono selectable">ui.render · {error.message}</p>
        <p>
          Your project files are unchanged. Reloading the view usually fixes this; the log has the
          details.
        </p>
        <div className="actions">
          <button className="button button-primary" onClick={() => this.setState({ error: null })}>
            Reload view
          </button>
          {inTauri() && (
            <button className="button" onClick={() => ipc.openLogFolder().catch(() => {})}>
              View log
            </button>
          )}
        </div>
      </div>
    );
  }
}
