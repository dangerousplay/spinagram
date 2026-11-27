import { Frame, Title, Row, Chart } from "@spinagram/slides";

// Parts of a whole: a doughnut with a centre label, a single-value ring, and a waterfall.
export default () => (
  <Frame>
    <Title>Parts and progress</Title>
    <Row>
      <Chart
        width={540}
        height={600}
        spec={{ type: "doughnut", categories: ["Services", "Libraries", "Tools"], series: [{ name: "Components", values: [70, 33, 18] }], centerLabel: "121" }}
      />
      <Chart width={400} height={600} spec={{ type: "ring", categories: ["Done"], series: [{ name: "Done", values: [0] }], value: 72, max: 100, centerLabel: "72%" }} />
      <Chart
        width={680}
        height={600}
        spec={{
          type: "waterfall",
          categories: ["Start", "Hires", "Churn", "Upsell", "End"],
          series: [{ name: "Headcount", values: [100, 30, -12, 18, 136] }],
          totals: [0, 4],
        }}
      />
    </Row>
  </Frame>
);
