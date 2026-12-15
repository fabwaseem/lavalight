import React from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";
import App from "./App";
import { JobProvider } from "./job";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <JobProvider>
      <App />
    </JobProvider>
  </React.StrictMode>,
);
