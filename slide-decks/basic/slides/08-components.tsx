import { Frame, Title, Banner, Badge, Progress, Timeline, Chevron, Rail } from "@spinagram/slides";

// The slide vocabulary: banner, badge, progress, timeline, chevron steps and a rail callout. Every one exports natively.
export default () => (
  <Frame style={{ gap: 52 }}>
    <Title>Components</Title>
    <Banner tone="accent">Delivery speed improved for the fourth quarter in a row</Banner>
    <Chevron steps={["Plan", "Build", "Review", "Ship"]} />
    <Timeline events={[{ date: "Jan", label: "Kick-off" }, { date: "Mar", label: "First release" }, { date: "Jun", label: "Scale-up" }, { date: "Sep", label: "Review" }]} />
    <Progress label="Migration" value={72} />
    <Rail title="Why it matters" tone="positive">Smaller changes ship faster and fail less often. <Badge tone="warning">Draft</Badge></Rail>
  </Frame>
);
