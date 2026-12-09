import { Component, type ErrorInfo, type ReactNode } from "react";
import { translate, type Locale } from "../i18n";
import { describeError, log } from "../log";
import { copyText } from "../rules";
import { Button } from "./button";

type Props = { children: ReactNode };
type State = { error: Error | null; copied: boolean };

/** The i18n provider may itself have crashed, so read the locale directly. */
function bootstrapLocale(): Locale {
  try {
    return localStorage.getItem("agent-sync:locale") === "en" ? "en" : "zh";
  } catch {
    return "zh";
  }
}

/**
 * Without this, a render crash leaves the last paint on screen and swallows
 * every click — indistinguishable from a frozen app. The fallback makes the
 * failure visible and copies the details for a bug report.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null, copied: false };

  static getDerivedStateFromError(error: Error): Partial<State> {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo): void {
    log.error(
      `react crash: ${describeError(error)} | component ${info.componentStack ?? "unknown"}`,
    );
  }

  private reload = (): void => {
    window.location.reload();
  };

  private copy = async (): Promise<void> => {
    const locale = bootstrapLocale();
    const details = this.state.error
      ? describeError(this.state.error)
      : translate(locale, "errors.crashUnknown");
    try {
      await copyText(details);
      this.setState({ copied: true });
    } catch {
      log.error("cannot copy crash details to the clipboard");
    }
  };

  render(): ReactNode {
    const { error } = this.state;
    if (!error) return this.props.children;

    const locale = bootstrapLocale();
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
        <h1 className="text-sm font-semibold text-fg">
          {translate(locale, "errors.crashTitle")}
        </h1>
        <p className="max-w-md text-xs text-fg-muted">
          {translate(locale, "errors.crashBody")}
        </p>
        <pre className="max-h-40 w-full max-w-xl overflow-auto rounded-sm border border-line bg-surface p-2 text-left text-2xs text-fg-subtle">
          {describeError(error)}
        </pre>
        <div className="flex gap-2">
          <Button onClick={this.reload} variant="primary">
            {translate(locale, "errors.crashReload")}
          </Button>
          <Button onClick={() => void this.copy()}>
            {this.state.copied
              ? translate(locale, "errors.crashCopied")
              : translate(locale, "errors.crashCopy")}
          </Button>
        </div>
      </div>
    );
  }
}
