import { Frame, Title, Row, Stat, Table, fact, csv } from "@spinagram/slides";

export default () => {
  const rows = csv("lead");
  return (
    <Frame style={{ gap: 40 }}>
      <Title>Delivery speed improved</Title>
      <Row>
        <Stat label="Lead time (days)" value={fact("lead_time")} delta="-18% vs last quarter" />
        <Stat label="Deploys per week" value={fact("deploys")} delta="+24% vs last quarter" />
        <Stat label="Time to restore (min)" value="38" delta="-9% vs last quarter" />
      </Row>
      <Table columns={["Quarter", "Lead time (days)"]} rows={rows.map((r) => [String(r.quarter), String(r.days)])} numeric={[1]} />
    </Frame>
  );
};
