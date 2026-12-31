import React from "react";

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
}

/**
 * Top-level React Error Boundary preventing runtime exceptions from leaving
 * WebKitGTK / WebView2 on a blank screen.
 */
export class ErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  constructor(props: { children: React.ReactNode }) {
    super(props);
    this.state = { hasError: false, message: "" };
  }

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    const message =
      error instanceof Error ? error.message : String(error ?? "Unknown error");
    return { hasError: true, message };
  }

  componentDidCatch(error: unknown, info: React.ErrorInfo): void {
    console.error("DUBS UI crashed:", error, info.componentStack);
  }

  private handleReload = (): void => {
    window.location.reload();
  };

  private handleResetSettings = (): void => {
    try {
      localStorage.clear();
    } catch {
      // ignore storage errors
    }
    window.location.reload();
  };

  render(): React.ReactNode {
    if (!this.state.hasError) return this.props.children;

    return (
      <div className="flex h-screen w-screen flex-col items-center justify-center bg-background p-6 text-foreground">
        <div className="w-full max-w-md space-y-4 rounded-2xl border border-border bg-card p-6 shadow-lg">
          <h1 className="text-lg font-semibold">DUBS encountered an unexpected error</h1>
          <p className="rounded-lg bg-muted p-3 font-mono text-xs text-muted-foreground break-words">
            {this.state.message || "A rendering error occurred."}
          </p>
          <div className="flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={this.handleResetSettings}
              className="rounded-lg border border-border px-3 py-1.5 text-sm font-medium hover:bg-muted"
            >
              Reset Settings
            </button>
            <button
              type="button"
              onClick={this.handleReload}
              className="rounded-lg bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground hover:opacity-90"
            >
              Reload
            </button>
          </div>
        </div>
      </div>
    );
  }
}
