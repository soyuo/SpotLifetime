import React from "react";
import ReactDOM from "react-dom/client";
import { QueryClientProvider } from "@tanstack/react-query";
import { BrowserRouter } from "react-router-dom";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import App from "./App";
import TrayPanel from "./Tray";
import { queryClient } from "./query-client";
import "./styles.css";
import "./theme.css";
import "./desktop-settings.css";

const root = document.getElementById("root");
const isTrayWindow = isTauri() && getCurrentWebviewWindow().label === "tray";

if (root) {
  ReactDOM.createRoot(root).render(
    <React.StrictMode>
      {isTrayWindow ? <TrayPanel /> : (
        <QueryClientProvider client={queryClient}>
          <BrowserRouter><App /></BrowserRouter>
        </QueryClientProvider>
      )}
    </React.StrictMode>,
  );
}
