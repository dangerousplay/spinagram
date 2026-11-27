import { Frame, Title, Text, Chart } from "@spinagram/slides";

// One chart, declared once: the preview draws it and PowerPoint gets a native chart (Edit data works).
export default () => (
  <Frame>
    <Title>Deploys per week by quarter</Title>
    <Text>The dashed line is the average; the highlighted bar is the record.</Text>
    <Chart
      width={1500}
      height={560}
      spec={{
        type: "column",
        categories: ["Q1", "Q2", "Q3", "Q4", "Q5", "Q6"],
        series: [{ name: "Deploys", values: [200, 240, 280, 260, 330, 420] }],
        reference: { value: 288, label: "avg 288" },
        highlight: 5,
      }}
    />
  </Frame>
);
