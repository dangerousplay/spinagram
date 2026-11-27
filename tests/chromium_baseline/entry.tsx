// Mounts one slide of the example deck with react-dom (the slide files are copied next to this file as ./deck by the test).
import { createRoot } from "react-dom/client";
import Title from "./deck/slides/01-title";
import Kpis from "./deck/slides/02-kpis";
import Bars from "./deck/slides/03-bars";
import Table from "./deck/slides/04-table";
import Dark from "./deck/slides/05-dark";

const slides: Record<string, () => JSX.Element> = { title: Title, kpis: Kpis, bars: Bars, table: Table, dark: Dark };
const Comp = slides[location.hash.slice(1)];
createRoot(document.getElementById("root") as HTMLElement).render(<Comp />);
