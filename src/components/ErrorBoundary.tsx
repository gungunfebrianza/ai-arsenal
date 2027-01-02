import React from "react";
import { hideWindow } from "../api";

interface ErrorBoundaryState {
  error: Error | null;
  copied: boolean;
}

/** Shows a recovery screen instead of an empty window when rendering fails. */
export class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { error: null, copied: false };

  static getDerivedStateFromError(error: unknown): Partial<ErrorBoundaryState> {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error("[AI Arsenal ErrorBoundary]", error, info.componentStack);
  }

  copyDetails = async () => {
    const { error } = this.state;
    try {
      await navigator.clipboard.writeText(
        error?.stack ?? error?.message ?? "Unknown error",
      );
      this.setState({ copied: true });
    } catch {
      // The message is on screen and can be selected instead
    }
  };

  render() {
    const { error, copied } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="crash-screen" role="alert">
        <h1>AI Arsenal hit a display problem</h1>
        <p>
          Your settings and Vault are safe. Tracking and alerts keep running in
          the background.
        </p>
        <pre>{error.message}</pre>
        <div className="crash-actions">
          <button
            type="button"
            className="primary-pill-btn"
            onClick={() => window.location.reload()}
          >
            Reload
          </button>
          <button
            type="button"
            className="secondary-btn"
            onClick={this.copyDetails}
          >
            {copied ? "Copied" : "Copy details"}
          </button>
          <button
            type="button"
            className="secondary-btn"
            onClick={() => hideWindow().catch(() => {})}
          >
            Hide
          </button>
        </div>
      </div>
    );
  }
}
