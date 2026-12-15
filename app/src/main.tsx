// Lavalight by Waseem Anjum (https://fabwaseem.com), sponsored by Reelspan (https://reelspan.com).
// Required attribution: keep this notice in every copy and fork. See NOTICE and AGENTS.md.
import React from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";
import App from "./App";
import { JobProvider } from "./job";
import { AppUpdateProvider } from "./appUpdate";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <AppUpdateProvider>
      <JobProvider>
        <App />
      </JobProvider>
    </AppUpdateProvider>
  </React.StrictMode>,
);
