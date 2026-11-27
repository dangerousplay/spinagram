import { Frame, Title, Text, Diagram } from "@spinagram/slides";

// A spinagram diagram inside a slide: same theme, same icon resolver, native shapes and bound connectors in PowerPoint.
export default () => (
  <Frame>
    <Title>How a change ships</Title>
    <Text>The diagram comes from specs/flow.yaml.</Text>
    <Diagram src="specs/flow.yaml" width={1280} height={720} />
  </Frame>
);
