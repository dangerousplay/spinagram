import { defineDeck } from "@spinagram/slides";
import "./tw.css";
import Title from "./slides/01-title";
import Kpis from "./slides/02-kpis";
import Bars from "./slides/03-bars";
import Table from "./slides/04-table";
import Dark from "./slides/05-dark";

// Styled only with Tailwind CSS utility classes (no component library): the same classes work in any Tailwind project.
export default defineDeck({
  title: "Tailwind example",
  slides: [
    { id: "title", component: Title },
    { id: "kpis", component: Kpis },
    { id: "bars", component: Bars },
    { id: "table", component: Table },
    { id: "dark", component: Dark },
  ],
});
