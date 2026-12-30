import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { APP } from "../name";
import "../styles.css";
import "./phone.css";
import { Phone } from "./Phone";

document.title = APP;
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Phone />
  </StrictMode>,
);
