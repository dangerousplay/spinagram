import { Frame, Title, Row, Chart } from "@spinagram/slides";

// Horizontal bars, a bullet chart and a heatmap of synthetic numbers.
export default () => (
  <Frame>
    <Title>Comparisons</Title>
    <Row>
      <Chart
        width={530}
        height={700}
        spec={{ type: "bar", categories: ["North", "South", "East", "West"], series: [{ name: "Days", values: [3.8, 4.9, 4.1, 4.0] }], highlight: 1 }}
      />
      <Chart
        width={530}
        height={700}
        spec={{ type: "bullet", categories: ["Revenue", "Profit"], series: [{ name: "Actual", values: [270, 85] }], ranges: [150, 225, 300], target: 250 }}
      />
      <Chart
        width={530}
        height={700}
        spec={{
          type: "heatmap",
          categories: ["Mon", "Tue", "Wed", "Thu"],
          series: [
            { name: "Morning", values: [2, 5, 8, 3] },
            { name: "Noon", values: [6, 9, 7, 4] },
            { name: "Evening", values: [1, 3, 2, 8] },
          ],
        }}
      />
    </Row>
  </Frame>
);
