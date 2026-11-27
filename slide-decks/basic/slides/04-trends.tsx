import { Frame, Title, Row, Chart } from "@spinagram/slides";

const quarters = ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6"];

// Lines with an event marker, a goal band and a forecast segment; stacked columns with a legend.
export default () => (
  <Frame>
    <Title>Trends</Title>
    <Row>
      <Chart
        width={820}
        height={600}
        spec={{
          type: "line",
          categories: quarters,
          series: [
            { name: "Deploys", values: [200, 240, 280, 260, 330, 420] },
            { name: "Reviews", values: [120, 150, 170, 190, 210, 250] },
          ],
          bands: [{ from: 100, to: 200, label: "goal band" }],
          events: [{ category: 2, label: "launch" }],
          forecastFrom: 5,
        }}
      />
      <Chart
        width={820}
        height={600}
        spec={{
          type: "stacked",
          categories: quarters,
          series: [
            { name: "Services", values: [40, 44, 50, 55, 61, 70] },
            { name: "Libraries", values: [20, 22, 25, 24, 30, 33] },
            { name: "Tools", values: [10, 12, 12, 15, 16, 18] },
          ],
        }}
      />
    </Row>
  </Frame>
);
