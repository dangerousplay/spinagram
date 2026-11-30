import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import SlidesPage, { loadDeck } from "./slides/SlidesPage";
import "./index.css";

// `spinagram deck serve` exposes /api/deck; the diagram server does not, so the same bundle serves both.
loadDeck().then((deck) => {
  createRoot(document.getElementById("root")!).render(<StrictMode>{deck ? <SlidesPage initial={deck} /> : <App />}</StrictMode>);
});
