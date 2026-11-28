import { Frame, Title, Text, Diagram } from "@spinagram/slides";

// A spinagram diagram inside a slide: same theme, same icon resolver, native shapes and bound connectors in PowerPoint.
export default () => (
  <Frame>
    <Title>How a change ships</Title>
    <Text>Two approvers gate every release; a failed rollout returns to the commit.</Text>
    <Diagram src="specs/flow.yaml" />
  </Frame>
);
