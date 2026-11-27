import { Frame, Text } from "@spinagram/slides";

// A title slide: the title is the slide, set large and centred vertically, with one accent rule.
export default () => (
  <Frame style={{ justifyContent: "center", gap: 40 }}>
    <div style={{ width: 160, height: 12, borderRadius: 6, background: "var(--sp-accent)" }} />
    <div className="sp-title" style={{ fontSize: 120, lineHeight: 1.05 }}>Quarterly review</div>
    <Text>Example Co engineering. Synthetic numbers for illustration.</Text>
  </Frame>
);
