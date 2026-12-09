import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { installGlobalErrorHandlers, log, startHeartbeat } from "./log";
import { applyInitialTheme } from "./theme";
import { ErrorBoundary } from "./ui/error-boundary";

applyInitialTheme();
// Before anything can throw: a crash has to reach the log file, not just devtools.
installGlobalErrorHandlers();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </React.StrictMode>,
);

startHeartbeat();
log.info("ui mounted");
