import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "./App.css";
import { GlobalProvider } from "@/contexts/GlobalProvider";
import { Toaster } from "@/components/kit";
import { ErrorBoundary } from "@/components/shared/error-boundary";

const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);

root.render(
  <React.StrictMode>
    <ErrorBoundary>
      <GlobalProvider>
        <App />
        <Toaster />
      </GlobalProvider>
    </ErrorBoundary>
  </React.StrictMode>
);
