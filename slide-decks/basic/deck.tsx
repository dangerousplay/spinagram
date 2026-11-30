import { defineDeck } from "@spinagram/slides";
import Title from "./slides/01-title";
import Kpis from "./slides/02-kpis";
import Chart from "./slides/03-chart";
import Trends from "./slides/04-trends";
import Parts from "./slides/05-parts";
import Compare from "./slides/06-compare";
import FlowSlide from "./slides/07-diagram";
import Components from "./slides/08-components";

// Order, theme and data sources of the deck. Every number on a slide comes from a source declared here.
export default defineDeck({
  title: "Example Co quarterly review",
  data: {
    facts: { kind: "facts", path: "data/facts.json", example: true },
    lead: { kind: "csv", path: "data/lead-time.csv", example: true },
  },
  slides: [
    { id: "title", component: Title, notes: "Welcome everyone." },
    { id: "kpis", component: Kpis, notes: "Lead time fell for the fourth quarter in a row." },
    { id: "chart", component: Chart, notes: "Quarter 6 is the highest on record." },
    { id: "trends", component: Trends, notes: "Lines and stacked columns." },
    { id: "parts", component: Parts, notes: "Doughnut, ring and waterfall." },
    { id: "compare", component: Compare, notes: "Bars, bullet and heatmap." },
    { id: "flow", component: FlowSlide, notes: "A diagram from the shared diagram pipeline." },
    { id: "components", component: Components, notes: "The slide vocabulary." },
  ],
});
